//! Webcam no macOS: a imagem sai pela câmera virtual do OBS, que precisa estar
//! instalada e autorizada uma vez. Aqui só se acompanha e se explica o estado.

use std::process::Command;
use std::time::Duration;

use fotograma_core::shm;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

const OBS: &str = "/Applications/OBS.app";

pub fn start() -> Value {
    json!({ "event": "camera", "mac": true, "obs": std::path::Path::new(OBS).exists(), "ready": shm::present(), "state": shm::state() })
}

/// Avisa a janela quando o OBS é instalado, autorizado ou removido.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last = Value::Null;
        loop {
            let now = start();
            if now != last {
                if let Ok(e) = super::engine() {
                    e.remember(now.clone());
                }
                let _ = app.emit("engine", now.clone());
                last = now;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Leva a pessoa ao passo que falta: baixar o OBS, ligar a câmera dele ou dar a permissão.
pub fn setup() -> Result<Value, String> {
    let now = start();
    let args: &[&str] = if now["ready"] == true {
        &["x-apple.systempreferences:com.apple.preference.security?Privacy_Camera"]
    } else if now["obs"] == true {
        &["-a", OBS, "--args", "--startvirtualcam"]
    } else {
        &["https://obsproject.com/download"]
    };
    Command::new("/usr/bin/open").args(args).status().map_err(|e| e.to_string())?;
    Ok(now)
}

pub fn handle_args() -> bool {
    false
}
