//! Webcam virtual: as DLLs DirectShow de 64 e 32 bits vão dentro do executável.
//!
//! O registro por usuário, feito a cada início, não pede administrador. Apps
//! executados como administrador ignoram esse registro; para eles existe o
//! registro do sistema, em um único pedido de UAC.

use std::path::PathBuf;

use fotograma_core::{proto, rtc, web};
use serde_json::{json, Value};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

const BUILDS: [(&str, &[u8], REG_SAM_FLAGS); 2] = [
    ("FotogramaCam64.dll", include_bytes!("../../../vcam/out/FotogramaCam64.dll"), KEY_WOW64_64KEY),
    ("FotogramaCam32.dll", include_bytes!("../../../vcam/out/FotogramaCam32.dll"), KEY_WOW64_32KEY),
];
const CLSID: &str = "{7E1D3C52-9B0A-4F6E-8C47-5A2B90D4E1F3}";
const CATEGORY: &str = "{860BB310-5D01-11D0-BD3B-00A0C911CE86}";
const CLASSES: &str = r"Software\Classes\CLSID";

/// Uma pasta por versão: apps com a DLL antiga aberta continuam com ela.
fn dir(system: bool) -> PathBuf {
    let digest = ring::digest::digest(&ring::digest::SHA256, &[BUILDS[0].1, BUILDS[1].1].concat());
    let tag: String = digest.as_ref()[..6].iter().map(|b| format!("{b:02x}")).collect();
    let base = std::env::var_os(if system { "ProgramFiles" } else { "LOCALAPPDATA" }).map(PathBuf::from).unwrap_or_default();
    base.join(if system { "Fotograma" } else { "FotogramaCam" }).join(format!("camera-{tag}"))
}

fn root(system: bool) -> HKEY {
    if system { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }
}

pub fn install(system: bool) -> Result<(), String> {
    for (file, bytes, view) in BUILDS {
        let path = dir(system).join(file);
        if std::fs::read(&path).map(|b| b != bytes).unwrap_or(true) {
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            let temp = path.with_extension("tmp");
            std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&temp, &path).map_err(|e| e.to_string())?;
        }
        let own = format!(r"{CLASSES}\{CLSID}");
        let instance = format!(r"{CLASSES}\{CATEGORY}\Instance\{CLSID}");
        for (key, name, value) in [
            (own.clone(), None, "Fotograma"),
            (format!(r"{own}\InprocServer32"), None, &*path.display().to_string()),
            (format!(r"{own}\InprocServer32"), Some("ThreadingModel"), "Both"),
            (instance.clone(), Some("CLSID"), CLSID),
            (instance, Some("FriendlyName"), "Fotograma"),
        ] {
            set(root(system), view, &key, name, value)?;
        }
    }
    Ok(())
}

pub fn uninstall(system: bool) {
    for (_, _, view) in BUILDS {
        for parent in [format!(r"{CLASSES}\{CATEGORY}\Instance"), CLASSES.to_string()] {
            unsafe {
                let mut key = HKEY::default();
                if RegOpenKeyExW(root(system), &HSTRING::from(parent), 0, KEY_ALL_ACCESS | view, &mut key).is_ok() {
                    let _ = RegDeleteTreeW(key, &HSTRING::from(CLSID));
                    let _ = RegCloseKey(key);
                }
            }
        }
    }
    // DLLs em uso por outro app ficam até ele fechar.
    let _ = std::fs::remove_dir_all(dir(system).parent().unwrap());
}

pub fn system_registered() -> bool {
    let key = HSTRING::from(format!(r"{CLASSES}\{CLSID}\InprocServer32"));
    let mut buf = [0u16; 1024];
    let mut size = 2048u32;
    let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, PCWSTR::null(), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)) }.is_ok();
    ok && String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]) == dir(true).join(BUILDS[0].0).display().to_string()
}

fn set(root: HKEY, view: REG_SAM_FLAGS, key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        RegCreateKeyExW(root, &HSTRING::from(key), 0, None, REG_OPTION_NON_VOLATILE, KEY_WRITE | view, None, &mut hkey, None)
            .ok().map_err(|e| format!("Registro da webcam: {e}"))?;
        let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
        let name = name.map(HSTRING::from);
        let result = RegSetValueExW(hkey, name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())), 0, REG_SZ, Some(bytes));
        let _ = RegCloseKey(hkey);
        result.ok().map_err(|e| format!("Registro da webcam: {e}"))
    }
}

/// Reabre este executável como administrador e espera terminar.
pub fn run_elevated(arg: &str) -> Result<(), String> {
    let exe = HSTRING::from(std::env::current_exe().map_err(|e| e.to_string())?.as_os_str());
    let arg = HSTRING::from(arg);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: PCWSTR(arg.as_ptr()), ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|_| "A permissão de administrador não foi concedida".to_string())?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if code == 0 { Ok(()) } else { Err(format!("A etapa de administrador falhou (código {code})")) }
    }
}

fn event(error: Option<String>) -> Value {
    json!({ "event": "camera", "error": error, "system": system_registered() })
}

/// Registra a webcam para este usuário; roda a cada abertura do programa.
pub fn start() -> Value {
    event(install(false).err())
}

/// Botão "Liberar no Windows".
pub fn setup() -> Result<Value, String> {
    run_elevated("--system-setup")?;
    Ok(event(None))
}

/// Modos usados pelo instalador e pela elevação. `true` = já terminou.
pub fn handle_args() -> bool {
    match std::env::args().nth(1).as_deref() {
        Some("--system-setup") => std::process::exit(if install(true).is_ok() && firewall(true) { 0 } else { 2 }),
        Some("--system-remove") => {
            uninstall(true);
            firewall(false);
            return true;
        }
        Some("--uninstall") => {
            uninstall(false);
            if system_registered() {
                let _ = run_elevated("--system-remove");
            }
            return true;
        }
        _ => {}
    }
    false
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
