//! Decodificação H.264 / HEVC pelo VideoToolbox. O quadro sai como
//! CVPixelBuffer e o Metal lê direto dele, sem cópia.

use std::ffi::{c_int, c_void};

use super::gpu::{Gpu, Native, Source};
use crate::proto::Codec;

extern "C" {
    fn fg_decoder_new(hevc: bool, sets: *const *const u8, sizes: *const usize, count: usize, ten: bool, status: *mut c_int) -> *mut c_void;
    fn fg_decode(d: *mut c_void, data: *const u8, size: usize, pts: i64, out: *mut *mut c_void) -> c_int;
}

pub struct Picture {
    pub pts_us: i64,
    buffer: Native,
}

impl Picture {
    pub fn source(&self) -> Source<'_> {
        Source::Picture(&self.buffer)
    }
}

pub struct Decoder {
    codec: Codec,
    ten: bool,
    /// SPS/PPS (e VPS) da sessão atual; mudou, abre outra.
    sets: Vec<Vec<u8>>,
    session: Option<Native>,
    pub name: String,
}

pub fn init_thread() -> Result<(), String> {
    Ok(())
}

/// Todo Mac com macOS 13 lê os dois.
pub fn supports(_codec: Codec) -> bool {
    true
}

impl Decoder {
    pub fn new(codec: Codec, _width: u32, _height: u32, _fps: u32, ten: bool, _gpu: &Gpu) -> Result<Self, String> {
        Ok(Self { codec, ten, sets: vec![], session: None, name: "VideoToolbox".into() })
    }

    /// Recebe um quadro em Annex B e devolve a imagem pronta.
    pub fn decode(&mut self, data: &[u8], pts_us: i64) -> Result<Vec<Picture>, String> {
        let r = self.decode_inner(data, pts_us);
        if r.is_err() {
            // Recomeça limpo no próximo quadro-chave.
            self.session = None;
            self.sets.clear();
        }
        r
    }

    fn decode_inner(&mut self, data: &[u8], pts_us: i64) -> Result<Vec<Picture>, String> {
        let (sets, frame) = split(self.codec, data);
        if !sets.is_empty() && sets != self.sets {
            let (ptrs, sizes): (Vec<_>, Vec<_>) = sets.iter().map(|s| (s.as_ptr(), s.len())).unzip();
            let mut status = 0;
            let p = unsafe { fg_decoder_new(self.codec == Codec::Hevc, ptrs.as_ptr(), sizes.as_ptr(), sets.len(), self.ten, &mut status) };
            if p.is_null() {
                return Err(format!("Decoder: VideoToolbox {status}"));
            }
            self.session = Some(Native(p));
            self.sets = sets;
        }
        let Some(s) = self.session.as_ref().filter(|_| !frame.is_empty()) else { return Ok(vec![]) };
        let mut out = std::ptr::null_mut();
        let status = unsafe { fg_decode(s.0, frame.as_ptr(), frame.len(), pts_us, &mut out) };
        if status != 0 {
            return Err(format!("Decode failed: VideoToolbox {status}"));
        }
        Ok(if out.is_null() { vec![] } else { vec![Picture { pts_us, buffer: Native(out) }] })
    }
}

/// Separa os parâmetros do quadro, e troca os marcadores do Annex B por tamanhos de 4 bytes.
fn split(codec: Codec, data: &[u8]) -> (Vec<Vec<u8>>, Vec<u8>) {
    let (mut sets, mut frame) = (Vec::new(), Vec::with_capacity(data.len() + 16));
    for n in crate::mp4::nals(data).into_iter().filter(|n| !n.is_empty()) {
        let kind = match codec { Codec::H264 => n[0] & 0x1f, Codec::Hevc => (n[0] >> 1) & 0x3f };
        match (codec, kind) {
            (Codec::H264, 7 | 8) | (Codec::Hevc, 32..=34) => sets.push(n.to_vec()),
            (Codec::H264, 9) | (Codec::Hevc, 35) => {}
            _ => {
                frame.extend((n.len() as u32).to_be_bytes());
                frame.extend(n);
            }
        }
    }
    (sets, frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_access_unit() {
        let (sets, frame) = split(Codec::H264, &[0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x67, 1, 0, 0, 1, 0x68, 2, 0, 0, 1, 0x65, 3, 4]);
        assert_eq!(sets, vec![vec![0x67, 1], vec![0x68, 2]]);
        assert_eq!(frame, vec![0, 0, 0, 3, 0x65, 3, 4]);
    }
}
