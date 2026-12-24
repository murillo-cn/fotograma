//! Saída para a webcam no macOS, pela câmera virtual do OBS. Mesma interface da
//! memória compartilhada do Windows (`../shm.rs`).

use std::ffi::{c_char, c_int, c_void, CString};

extern "C" {
    fn fg_camera_new(lock: *const c_char) -> *mut c_void;
    fn fg_camera_push(c: *mut c_void, data: *const u8, w: u32, h: u32);
    fn fg_camera_clear(c: *mut c_void);
    fn fg_camera_free(c: *mut c_void);
    fn fg_camera_present() -> bool;
    fn fg_camera_state() -> c_int;
}

pub struct Shm {
    camera: *mut c_void,
    frame: Vec<u8>,
}
unsafe impl Send for Shm {}

/// A câmera do OBS está instalada e autorizada neste Mac?
pub fn present() -> bool {
    unsafe { fg_camera_present() }
}

/// 0 parada, 1 enviando, 2 ausente, 3 sem permissão de câmera, 4 recusada pelo sistema.
pub fn state() -> i32 {
    unsafe { fg_camera_state() }
}

impl Shm {
    pub fn create() -> Result<Self, String> {
        let dir = crate::identity::data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let lock = CString::new(dir.join("aberto.lock").to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let camera = unsafe { fg_camera_new(lock.as_ptr()) };
        if camera.is_null() { Err("O Fotograma já está aberto".into()) } else { Ok(Self { camera, frame: vec![] }) }
    }

    pub fn publish(&mut self, width: usize, height: usize, _fps: u32, _pts_us: i64, fill: impl FnOnce(&mut [u8])) {
        if width == 0 || height == 0 {
            return;
        }
        self.frame.resize(width * height * 3 / 2, 0);
        fill(&mut self.frame);
        unsafe { fg_camera_push(self.camera, self.frame.as_ptr(), width as u32, height as u32) }
    }

    pub fn clear(&mut self) {
        unsafe { fg_camera_clear(self.camera) }
    }
}

impl Drop for Shm {
    fn drop(&mut self) {
        unsafe { fg_camera_free(self.camera) }
    }
}
