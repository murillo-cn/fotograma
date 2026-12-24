//! Motor do Fotograma. A janela (Tauri) só conversa com [`app::App`].

pub mod app;
pub mod decoder;
pub mod engine;
pub mod gpu;
pub mod grade;
pub mod identity;
pub mod looks;
pub mod mp4;
pub mod nv12;
pub mod proto;
pub mod record;
pub mod rtc;
pub mod shm;
pub mod usb;
pub mod web;

pub use app::App;
