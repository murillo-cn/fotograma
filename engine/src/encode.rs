//! Encoder da gravação com cor, pelo Media Foundation.

use std::path::Path;
use std::sync::Arc;

use windows::core::{Interface, HSTRING};
use windows::Win32::Media::MediaFoundation::*;

use crate::record::Msg;

/// HEVC por hardware (NVENC, Quick Sync, AMF) e, na falta, H.264.
pub(crate) fn encode(path: &Path, w: u32, h: u32, fps: u32, rx: std::sync::mpsc::Receiver<Msg>, name: Arc<std::sync::Mutex<String>>) -> Result<(), String> {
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
