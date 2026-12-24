#![cfg_attr(windows, windows_subsystem = "windows")]
//! Casca do Fotograma: janela, bandeja, webcam virtual e ponte para o motor.

#[cfg_attr(target_os = "macos", path = "vcam_mac.rs")]
mod vcam;

use std::sync::{Arc, OnceLock};

use fotograma_core::App;
use serde_json::{json, Value};
use tauri::ipc::Response;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

static ENGINE: OnceLock<Result<Arc<App>, String>> = OnceLock::new();

fn engine() -> Result<&'static Arc<App>, String> {
    ENGINE.get().ok_or("Iniciando")?.as_ref().map_err(Clone::clone)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

/// Exportação de preset: grava em Downloads, sem sobrescrever, e mostra o arquivo na pasta.
fn save_file(app: &AppHandle, args: &Value) -> Result<Value, String> {
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let path = fotograma_core::identity::save_new(&dir, args["name"].as_str().unwrap_or("preset.json"), args["text"].as_str().unwrap_or(""))
        .map_err(|e| format!("Não foi possível salvar em Downloads: {e}"))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(&path).status();
    Ok(json!({ "path": path }))
}

/// Abre o endereço do APK no navegador do computador.
fn open_apk() -> Result<Value, String> {
    let program = if cfg!(windows) { "explorer" } else { "/usr/bin/open" };
    std::process::Command::new(program).arg(fotograma_core::app::APK).spawn().map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

#[tauri::command]
async fn call(app: AppHandle, command: String, args: Value) -> Result<Value, String> {
    blocking(move || match (command.as_str(), engine()) {
        ("systemSetup", _) => vcam::setup(),
        ("saveFile", _) => save_file(&app, &args),
        ("openApk", _) => open_apk(),
        // Sem motor a janela ainda abre e explica o motivo.
        ("snapshot", Err(e)) => Ok(json!({ "events": [{ "event": "fatal", "text": e }], "look": { "grade": fotograma_core::grade::Grade::default(),
            "framing": fotograma_core::grade::Framing::default(), "monitor": fotograma_core::engine::Monitor::default() }, "presets": [], "luts": [], "ui": {}, "recordDir": "" })),
        (_, e) => e?.call(&command, args),
    }).await?
}

/// Quadro do preview: 3 × u32 (sequência, largura, altura) + NV12. Vazio = nada novo.
#[tauri::command]
async fn frame(after: u64) -> Result<Response, String> {
    blocking(move || {
        let Some(f) = engine()?.next_preview(after) else { return Ok(Response::new(Vec::new())) };
        let mut out = Vec::with_capacity(12 + f.data.len());
        for v in [f.seq as u32, f.width, f.height] {
            out.extend(v.to_le_bytes());
        }
        out.extend_from_slice(&f.data);
        Ok(Response::new(out))
    }).await?
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = (w.show(), w.unminimize(), w.set_focus());
    }
}

fn main() {
    if vcam::handle_args() {
        return;
    }
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    // FOTOGRAMA_DEPURAR=porta abre a janela para inspeção pelo DevTools; é o que tests/janela.cjs usa.
    #[cfg(windows)]
    if let Some(port) = std::env::var("FOTOGRAMA_DEPURAR").ok().and_then(|p| p.parse::<u16>().ok()) {
        for w in &mut context.config_mut().app.windows {
            w.additional_browser_args = Some(format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"));
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .invoke_handler(tauri::generate_handler![call, frame])
        .setup(|app| {
            let camera = vcam::start();
            let handle = app.handle().clone();
            // FOTOGRAMA_LOG=arquivo registra os eventos do motor, para diagnóstico.
            let log = std::env::var_os("FOTOGRAMA_LOG").and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()).map(std::sync::Mutex::new);
            let started = App::start(None, Arc::new(move |e: Value| {
                if let Some(f) = &log {
                    use std::io::Write;
                    let _ = writeln!(f.lock().unwrap(), "{e}");
                }
                let _ = handle.emit("engine", e);
            }));
            if let Ok(a) = &started {
                a.remember(camera);
            }
            let _ = ENGINE.set(started);
            #[cfg(target_os = "macos")]
            vcam::watch(app.handle().clone());

            // Fechar a janela mantém a webcam ligada na bandeja: uma chamada nunca perde a imagem.
            let open = MenuItem::with_id(app, "open", "Abrir o Fotograma", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Fotograma")
                .menu(&Menu::with_items(app, &[&open, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(context)
        .expect("O Fotograma não conseguiu iniciar")
        .run(|_app, event| match event {
            RunEvent::Exit => {
                if let Ok(e) = engine() {
                    let _ = e.call("recordStop", Value::Null); // fecha o arquivo antes de sair
                    e.save();
                }
            }
            // Clique no ícone do Dock com a janela fechada.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => show_main(_app),
            _ => {}
        });
}
