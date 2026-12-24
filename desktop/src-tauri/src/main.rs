#![windows_subsystem = "windows"]
//! Casca do Fotograma: janela, bandeja, webcam virtual e ponte para o motor.

mod vcam;

use std::sync::{Arc, OnceLock};

use fotograma_core::{proto, rtc, web, App};
use serde_json::{json, Value};
use tauri::ipc::Response;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

static ENGINE: OnceLock<Result<Arc<App>, String>> = OnceLock::new();

fn engine() -> Result<&'static Arc<App>, String> {
    ENGINE.get().ok_or("Iniciando")?.as_ref().map_err(Clone::clone)
}

fn camera_event(error: Option<String>) -> Value {
    json!({ "event": "camera", "error": error, "system": vcam::system_registered() })
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn call(command: String, args: Value) -> Result<Value, String> {
    blocking(move || match (command.as_str(), engine()) {
        ("systemSetup", _) => {
            vcam::run_elevated("--system-setup")?;
            Ok(camera_event(None))
        }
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

/// Libera a entrada de celulares no Firewall do Windows, em qualquer perfil de rede.
fn firewall(add: bool) -> bool {
    use std::os::windows::process::CommandExt;
    let netsh = |args: &[&str]| std::process::Command::new("netsh").args(["advfirewall", "firewall"]).args(args).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success());
    let name = "name=Fotograma (celulares)";
    netsh(&["delete", "rule", name]);
    let ports = format!("localport={},{}", proto::LISTEN_PORT, web::PORT);
    // Só a rede local: a porta nunca fica aberta para a internet.
    let udp = format!("localport={}", rtc::PORT);
    !add || [("protocol=TCP", &ports), ("protocol=UDP", &udp)].iter()
        .all(|(p, ports)| netsh(&["add", "rule", name, "dir=in", "action=allow", p, ports, "profile=any", "remoteip=localsubnet"]))
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = (w.show(), w.unminimize(), w.set_focus());
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--system-setup") => std::process::exit(if vcam::install(true).is_ok() && firewall(true) { 0 } else { 2 }),
        Some("--system-remove") => {
            vcam::uninstall(true);
            firewall(false);
            return;
        }
        Some("--uninstall") => {
            vcam::uninstall(false);
            if vcam::system_registered() {
                let _ = vcam::run_elevated("--system-remove");
            }
            return;
        }
        _ => {}
    }
    let mut context = tauri::generate_context!();
    // FOTOGRAMA_DEPURAR=porta abre a janela para inspeção pelo DevTools; é o que tests/janela.cjs usa.
    if let Some(port) = std::env::var("FOTOGRAMA_DEPURAR").ok().and_then(|p| p.parse::<u16>().ok()) {
        for w in &mut context.config_mut().app.windows {
            w.additional_browser_args = Some(format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"));
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .invoke_handler(tauri::generate_handler![call, frame])
        .setup(|app| {
            let camera = camera_event(vcam::install(false).err());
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
                    "quit" => {
                        if let Ok(e) = engine() {
                            let _ = e.call("recordStop", Value::Null); // fecha o arquivo antes de sair
                            e.save();
                        }
                        app.exit(0)
                    }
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
        .run(context)
        .expect("O Fotograma não conseguiu iniciar");
}
