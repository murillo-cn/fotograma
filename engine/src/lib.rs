//! Motor do Fotograma. A janela (Tauri) só conversa com [`app::App`].

pub mod app;
#[cfg_attr(target_os = "macos", path = "mac/decoder.rs")]
pub mod decoder;
#[cfg_attr(target_os = "macos", path = "mac/encode.rs")]
mod encode;
pub mod engine;
#[cfg_attr(target_os = "macos", path = "mac/gpu.rs")]
pub mod gpu;
pub mod grade;
pub mod identity;
pub mod looks;
pub mod mp4;
pub mod nv12;
pub mod params;
pub mod proto;
pub mod record;
pub mod rtc;
#[cfg_attr(target_os = "macos", path = "mac/camera.rs")]
pub mod shm;
pub mod usb;
pub mod web;

pub use app::App;
