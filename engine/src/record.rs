//! Gravação opcional: original (sem recompressão), com cor aplicada, ou ambos.
//! Cada arquivo tem a própria thread; disco ou encoder lentos descartam quadros
//! da gravação e nunca atrasam a webcam.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;

use windows::core::{Interface, HSTRING};
use windows::Win32::Media::MediaFoundation::*;

use crate::mp4::Mp4;
use crate::proto::Config;

enum Msg {
    Encoded { data: Arc<Vec<u8>>, key: bool, pts_us: i64 },
    Picture { data: Vec<u8>, pts_us: i64 },
}

struct Track {
    tx: Option<SyncSender<Msg>>,
    thread: Option<JoinHandle<Result<(), String>>>,
    shape: (u32, u32),
    waiting_key: bool,
}

impl Track {
    fn spawn(shape: (u32, u32), depth: usize, run: impl FnOnce(std::sync::mpsc::Receiver<Msg>) -> Result<(), String> + Send + 'static) -> Self {
        let (tx, rx) = sync_channel(depth);
        let thread = std::thread::Builder::new().name("fotograma-rec".into()).spawn(move || run(rx)).unwrap();
        Self { tx: Some(tx), thread: Some(thread), shape, waiting_key: true }
    }
    fn stop(&mut self) -> Result<(), String> {
        self.tx = None;
        self.thread.take().map_or(Ok(()), |t| t.join().unwrap_or_else(|_| Err("Gravação interrompida".into())))
    }
}

pub struct Recorder {
    dir: PathBuf,
    stamp: String,
    want_original: bool,
    want_graded: bool,
    original: Option<Track>,
    graded: Option<Track>,
    parts: u32,
    pub files: Vec<PathBuf>,
    pub dropped: Arc<AtomicU64>,
    pub encoder: Arc<std::sync::Mutex<String>>,
}

impl Recorder {
    pub fn new(dir: &Path, stamp: String, original: bool, graded: bool) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("Pasta de gravação: {e}"))?;
        Ok(Self { dir: dir.into(), stamp, want_original: original, want_graded: graded, original: None, graded: None, parts: 0, files: vec![], dropped: Default::default(), encoder: Default::default() })
    }

    fn path(&mut self, kind: &str) -> PathBuf {
        self.parts += 1;
        let base = format!("Fotograma {} {kind}", self.stamp);
        let mut p = self.dir.join(format!("{base}.mp4"));
        let mut n = 2;
        while p.exists() || self.files.contains(&p) {
            p = self.dir.join(format!("{base} ({n}).mp4"));
            n += 1;
        }
        self.files.push(p.clone());
        p
    }

    /// Nova configuração do celular: um MP4 não muda de formato no meio, abre outro.
    pub fn reconfigure(&mut self) -> Result<(), String> {
        self.original.take().map_or(Ok(()), |mut t| t.stop())
    }

    pub fn encoded(&mut self, config: &Config, rotation: u16, data: &Arc<Vec<u8>>, key: bool, pts_us: i64) -> Result<(), String> {
        if !self.want_original {
            return Ok(());
        }
        if self.original.is_none() {
            if !key {
                return Ok(());
            }
            let path = self.path("original");
            let config = config.clone();
            self.original = Some(Track::spawn((config.width, config.height), 240, move |rx| {
                let file = File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let mut mp4 = Mp4::new(BufWriter::with_capacity(1 << 20, file), config, rotation);
                for m in rx {
                    if let Msg::Encoded { data, key, pts_us } = m {
                        mp4.frame(&data, key, pts_us).map_err(|e| format!("Gravação original: {e}"))?;
                    }
                }
                mp4.finish().map(|_| ()).map_err(|e| e.to_string())
            }));
        }
        let t = self.original.as_mut().unwrap();
        if t.waiting_key && !key {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        t.waiting_key = false;
        match t.tx.as_ref().unwrap().try_send(Msg::Encoded { data: data.clone(), key, pts_us }) {
            Ok(()) => Ok(()),
            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                t.waiting_key = true; // sem este quadro, os próximos não decodificam até a chave
                self.dropped.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(_) => { self.want_original = false; Err(self.original.take().unwrap().stop().err().unwrap_or_default()) }
        }
    }

    pub fn wants_graded(&self) -> bool {
        self.want_graded
    }

    pub fn picture(&mut self, nv12: &[u8], w: u32, h: u32, fps: u32, pts_us: i64) -> Result<(), String> {
        if self.graded.as_ref().is_some_and(|t| t.shape != (w, h)) {
            self.graded.take().unwrap().stop()?;
        }
        if self.graded.is_none() {
            let path = self.path("cor");
            let name = self.encoder.clone();
            self.graded = Some(Track::spawn((w, h), 6, move |rx| encode(&path, w, h, fps, rx, name)));
        }
        let t = self.graded.as_ref().unwrap();
        match t.tx.as_ref().unwrap().try_send(Msg::Picture { data: nv12.to_vec(), pts_us }) {
            Ok(()) => Ok(()),
            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(_) => { self.want_graded = false; Err(self.graded.take().unwrap().stop().err().unwrap_or_default()) }
        }
    }

    pub fn finish(mut self) -> (Vec<PathBuf>, Option<String>) {
        let mut error = None;
        for t in [self.original.as_mut(), self.graded.as_mut()].into_iter().flatten() {
            if let Err(e) = t.stop() {
                error = Some(e);
            }
        }
        let files = self.files.into_iter().filter(|f| f.metadata().is_ok_and(|m| m.len() > 0)).collect();
        (files, error)
    }
}

/// HEVC por hardware (NVENC, Quick Sync, AMF) e, na falta, H.264.
fn encode(path: &Path, w: u32, h: u32, fps: u32, rx: std::sync::mpsc::Receiver<Msg>, name: Arc<std::sync::Mutex<String>>) -> Result<(), String> {
    crate::decoder::init_thread()?;
    unsafe {
        let mut chosen = None;
        let mut last = String::new();
        for (codec, label) in [(MFVideoFormat_HEVC, "HEVC"), (MFVideoFormat_H264, "H.264")] {
            match open_writer(path, w, h, fps, codec) {
                Ok(v) => { chosen = Some(v); *name.lock().unwrap() = label.into(); break }
                Err(e) => last = e.to_string(),
            }
        }
        let (writer, stream) = chosen.ok_or(format!("Nenhum encoder de vídeo disponível: {last}"))?;
        let mut base = None;
        let mut write = |data: &[u8], pts_us: i64| -> windows::core::Result<()> {
            let base = *base.get_or_insert(pts_us);
            let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut p = std::ptr::null_mut();
            buffer.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime((pts_us - base).max(0) * 10)?;
            sample.SetSampleDuration(10_000_000 / fps.max(1) as i64)?;
            writer.WriteSample(stream, &sample)
        };
        for m in rx {
            if let Msg::Picture { data, pts_us } = m {
                write(&data, pts_us).map_err(|e| format!("Gravação com cor: {e}"))?;
            }
        }
        writer.Finalize().map_err(|e| format!("Ao finalizar a gravação: {e}"))
    }
}

unsafe fn open_writer(path: &Path, w: u32, h: u32, fps: u32, codec: windows::core::GUID) -> windows::core::Result<(IMFSinkWriter, u32)> {
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 2)?;
    let attrs = attrs.unwrap();
    attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
    attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
    let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &attrs)?;
    let pack = |a: u32, b: u32| (a as u64) << 32 | b as u64;
    let kind = |sub: &windows::core::GUID| -> windows::core::Result<IMFMediaType> {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, sub)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    };
    let out = kind(&codec)?;
    // ~0,25 bit por pixel: 1080p30 em 16 Mbps, 4K30 em 62 Mbps.
    out.SetUINT32(&MF_MT_AVG_BITRATE, ((w as u64 * h as u64 * fps as u64) / 4).clamp(8_000_000, 120_000_000) as u32)?;
    let stream = writer.AddStream(&out)?;
    let input = kind(&MFVideoFormat_NV12)?;
    input.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
    writer.SetInputMediaType(stream, &input, None)?;
    writer.BeginWriting()?;
    let _ = writer.cast::<windows::core::IUnknown>();
    Ok((writer, stream))
}
