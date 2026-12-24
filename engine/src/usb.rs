//! Conexão por cabo. Android: `adb forward`. iPhone: túnel usbmux do serviço
//! da Apple (instalado com o iTunes ou o app Dispositivos Apple).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

fn adb_path() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        dirs.extend([d.join("adb"), d]);
    }
    #[cfg(windows)]
    if let Some(d) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(d).join(r"Android\Sdk\platform-tools"));
    }
    // Um app aberto pelo Finder não herda o PATH do Terminal.
    #[cfg(target_os = "macos")]
    {
        if let Some(d) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(d).join("Library/Android/sdk/platform-tools"));
        }
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    dirs.into_iter().map(|d| d.join(if cfg!(windows) { "adb.exe" } else { "adb" })).find(|p| p.is_file())
}

#[derive(Debug, Default)]
pub struct Android {
    pub installed: bool,
    pub addresses: Vec<String>,
    /// Há um aparelho no cabo esperando "Permitir depuração USB".
    pub unauthorized: bool,
}

pub fn android(port: u16) -> Android {
    let Some(adb) = adb_path() else { return Android::default() };
    let run = |args: &[&str]| -> Option<String> {
        let mut c = Command::new(&adb);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        let out = c.args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let mut found = Android { installed: true, ..Default::default() };
    for (serial, state) in parse_devices(&run(&["devices"]).unwrap_or_default()) {
        match state.as_str() {
            "device" => {
                // Porta local fixa por aparelho enquanto o adb estiver ativo: reaproveita o túnel.
                let remote = format!("tcp:{port}");
                let list = run(&["forward", "--list"]).unwrap_or_default();
                let local = list.lines().find_map(|l| {
                    let p: Vec<_> = l.split_whitespace().collect();
                    (p.len() == 3 && p[0] == serial && p[2] == remote).then(|| p[1].trim_start_matches("tcp:").to_string())
                });
                if let Some(p) = local.or_else(|| run(&["-s", &serial, "forward", "tcp:0", &remote]).map(|s| s.trim().to_string())) {
                    if p.parse::<u16>().is_ok() {
                        found.addresses.push(format!("127.0.0.1:{p}"));
                    }
                }
            }
            "unauthorized" => found.unauthorized = true,
            _ => {}
        }
    }
    found
}

fn parse_devices(text: &str) -> Vec<(String, String)> {
    text.lines().skip_while(|l| !l.starts_with("List of")).skip(1)
        .filter_map(|l| l.split_once('\t').map(|(a, b)| (a.to_string(), b.trim().to_string())))
        .collect()
}

fn exchange(sock: &mut TcpStream, body: &str) -> std::io::Result<String> {
    let plist = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>ClientVersionString</key><string>fotograma</string><key>ProgName</key><string>fotograma</string>{body}</dict></plist>");
    let mut msg = Vec::new();
    for v in [plist.len() as u32 + 16, 1, 8, 1] {
        msg.extend(v.to_le_bytes());
    }
    msg.extend(plist.as_bytes());
    sock.write_all(&msg)?;
    let mut head = [0u8; 16];
    sock.read_exact(&mut head)?;
    let len = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
    if !(16..1 << 20).contains(&len) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut reply = vec![0u8; len - 16];
    sock.read_exact(&mut reply)?;
    Ok(String::from_utf8_lossy(&reply).into_owned())
}

fn integers(plist: &str, key: &str) -> Vec<u32> {
    let tag = format!("<key>{key}</key>");
    plist.split(&tag).skip(1)
        .filter_map(|r| r.trim_start().strip_prefix("<integer>")?.split('<').next()?.parse().ok())
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn usbmux() -> std::io::Result<TcpStream> {
    TcpStream::connect_timeout(&([127, 0, 0, 1], 27015).into(), Duration::from_millis(200))
}

/// No macOS o usbmuxd já vem no sistema, em um soquete local; o descritor serve às mesmas chamadas de leitura e escrita.
#[cfg(target_os = "macos")]
fn usbmux() -> std::io::Result<TcpStream> {
    Ok(TcpStream::from(std::os::fd::OwnedFd::from(std::os::unix::net::UnixStream::connect("/var/run/usbmuxd")?)))
}

/// Túneis já abertos até o app em cada iPhone no cabo.
pub fn iphones(port: u16) -> Vec<TcpStream> {
    iphones_at(usbmux, port)
}

fn iphones_at(mux: impl Fn() -> std::io::Result<TcpStream>, port: u16) -> Vec<TcpStream> {
    let open = || -> std::io::Result<TcpStream> {
        let s = mux()?;
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        Ok(s)
    };
    let list = open().and_then(|mut s| exchange(&mut s, "<key>MessageType</key><string>ListDevices</string>")).unwrap_or_default();
    let mut ids = integers(&list, "DeviceID");
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .filter_map(|id| {
            let mut s = open().ok()?;
            let body = format!("<key>MessageType</key><string>Connect</string><key>DeviceID</key><integer>{id}</integer><key>PortNumber</key><integer>{}</integer>", port.swap_bytes());
            let reply = exchange(&mut s, &body).ok()?;
            (integers(&reply, "Number").first() == Some(&0)).then_some(s)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adb_devices() {
        let t = "* daemon started successfully\nList of devices attached\nR58M\tdevice\n192.168.0.4:5555\tunauthorized\n\n";
        assert_eq!(parse_devices(t), vec![("R58M".into(), "device".into()), ("192.168.0.4:5555".into(), "unauthorized".into())]);
    }

    #[test]
    fn usbmux_tunnel() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            for reply in ["<dict><key>DeviceList</key><array><dict><key>DeviceID</key><integer>7</integer></dict></array></dict>", "<dict><key>Number</key><integer>0</integer></dict>"] {
                let (mut s, _) = l.accept().unwrap();
                let mut head = [0u8; 16];
                s.read_exact(&mut head).unwrap();
                let mut body = vec![0; u32::from_le_bytes(head[..4].try_into().unwrap()) as usize - 16];
                s.read_exact(&mut body).unwrap();
                let body = String::from_utf8(body).unwrap();
                if reply.contains("Number") {
                    assert!(body.contains(&format!("<integer>{}</integer>", 47800u16.swap_bytes())) && body.contains("<integer>7</integer>"));
                }
                let mut m = Vec::new();
                for v in [reply.len() as u32 + 16, 1, 8, 1] { m.extend(v.to_le_bytes()); }
                m.extend(reply.as_bytes());
                if reply.contains("Number") { m.extend(b"OLA"); }
                s.write_all(&m).unwrap();
            }
        });
        let mut tunnels = iphones_at(|| TcpStream::connect(addr), 47800);
        assert_eq!(tunnels.len(), 1);
        let mut b = [0u8; 3];
        tunnels[0].read_exact(&mut b).unwrap();
        assert_eq!(&b, b"OLA");
        t.join().unwrap();
    }
}
