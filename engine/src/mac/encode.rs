//! Encoder da gravação com cor, pelo AVFoundation.

use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;
use std::sync::Arc;

use crate::gpu::Text;
use crate::record::Msg;

extern "C" {
    fn fg_writer_new(path: *const c_char, w: u32, h: u32, fps: u32, hevc: bool, bitrate: u32, err: *mut c_char) -> *mut c_void;
    fn fg_writer_push(r: *mut c_void, data: *const u8, us: i64, err: *mut c_char) -> c_int;
    fn fg_writer_finish(r: *mut c_void, err: *mut c_char) -> c_int;
}

/// HEVC e, na falta, H.264.
pub(crate) fn encode(path: &Path, w: u32, h: u32, fps: u32, rx: std::sync::mpsc::Receiver<Msg>, name: Arc<std::sync::Mutex<String>>) -> Result<(), String> {
    let mut err = Text::new();
    let file = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    // ~0,25 bit por pixel: 1080p30 em 16 Mbps, 4K30 em 62 Mbps.
    let rate = ((w as u64 * h as u64 * fps as u64) / 4).clamp(8_000_000, 120_000_000) as u32;
    let (writer, label) = [(true, "HEVC"), (false, "H.264")].into_iter()
        .map(|(hevc, label)| (unsafe { fg_writer_new(file.as_ptr(), w, h, fps, hevc, rate, err.ptr()) }, label))
        .find(|(p, _)| !p.is_null())
        .ok_or_else(|| format!("Nenhum encoder de vídeo disponível: {}", err.get()))?;
    *name.lock().unwrap() = label.into();
    let (mut base, mut result) = (None, Ok(()));
    for m in rx {
        let Msg::Picture { data, pts_us } = m else { continue };
        let at = (pts_us - *base.get_or_insert(pts_us)).max(0);
        if unsafe { fg_writer_push(writer, data.as_ptr(), at, err.ptr()) } != 0 {
            result = Err(format!("Gravação com cor: {}", err.get()));
            break;
        }
    }
    let end = unsafe { fg_writer_finish(writer, err.ptr()) };
    result.and(if end == 0 { Ok(()) } else { Err(format!("Ao finalizar a gravação: {}", err.get())) })
}
