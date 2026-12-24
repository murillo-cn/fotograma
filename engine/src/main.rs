//! Ferramenta de linha de comando, usada em testes e diagnóstico.
//!
//!   fotograma-cli [endereço]               recebe e publica na webcam virtual
//!   fotograma-cli bridge <porta> [endereço]  expõe os comandos em HTTP local
//!   fotograma-cli render                   lê da entrada padrão, um por linha:
//!       [nv12, largura, altura, 8|10, "sdr"|"hlg"|"applelog", {grade, framing}, saída, repetições]

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use fotograma_core::gpu::{Dest, Gpu, Renderer, Slot, Source};
use fotograma_core::grade::{Framing, Grade, Lut};
use fotograma_core::proto::{Color, Transfer};
use fotograma_core::App;
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("render") => render(),
        Some("bridge") => bridge(&args[1..]),
        _ => App::start(args.first().cloned(), Arc::new(|e| println!("{e}"))).map(|_app| loop { std::thread::park() }),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn render() -> Result<(), String> {
    fotograma_core::decoder::init_thread()?;
    let mut r = Renderer::new(Gpu::new()?)?;
    for line in std::io::stdin().lock().lines() {
        let a: Value = serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        println!("{}", render_one(&mut r, &a).unwrap_or_else(|e| json!({ "error": e })));
    }
    Ok(())
}

fn render_one(r: &mut Renderer, a: &Value) -> Result<Value, String> {
    let int = |i: usize| a[i].as_u64().unwrap_or(0) as u32;
    let text = |i: usize| a[i].as_str().ok_or("argumento ausente");
    let (w, h, ten, v) = (int(1), int(2), int(3) == 10, &a[5]);
    let color = match text(4)? {
        "hlg" => Color { bits: 10, transfer: Transfer::Hlg, bt2020: true, full_range: false },
        "applelog" => Color { bits: 10, transfer: Transfer::AppleLog, bt2020: true, full_range: false },
        _ => Color { bits: if ten { 10 } else { 8 }, ..Default::default() },
    };
    let grade: Grade = serde_json::from_value(v["grade"].clone()).unwrap_or_default();
    let framing: Framing = serde_json::from_value(v["framing"].clone()).unwrap_or_default();
    for id in [&grade.lut_technical, &grade.lut_creative].into_iter().flatten() {
        r.set_lut(id, Some(&Lut::parse(&std::fs::read_to_string(id).map_err(|e| e.to_string())?)?))?;
    }
    let data = std::fs::read(text(0)?).map_err(|e| e.to_string())?;
    let geo = framing.geometry(w, h, v["rotation"].as_u64().unwrap_or(0) as u16);
    let mut out = vec![0; (geo.width * geo.height * 3 / 2) as usize];
    let n = int(7).max(1);
    let started = Instant::now();
    for _ in 0..n {
        (|| {
            r.upload(Source::Memory(&data), w, h, ten)?;
            r.develop(Slot::Output, &grade, &geo, color)?;
            r.read(Slot::Output, None, Dest::Camera, geo.width, geo.height, &mut out)
        })().map_err(|e: fotograma_core::gpu::Error| e.to_string())?;
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0 / n as f64;
    std::fs::write(text(6)?, out).map_err(|e| e.to_string())?;
    Ok(json!({ "gpu": r.gpu.name, "width": geo.width, "height": geo.height, "ms": ms }))
}

/// Só para desenvolvimento: deixa a interface rodar em um navegador comum
/// contra o motor real. Escuta apenas em 127.0.0.1 e exige o cabeçalho próprio,
/// que páginas de outras origens não conseguem enviar sem preflight.
fn bridge(a: &[String]) -> Result<(), String> {
    let port: u16 = a.first().and_then(|p| p.parse().ok()).ok_or("porta")?;
    let log: Arc<Mutex<(u64, Vec<(u64, Value)>)>> = Default::default();
    let sink = log.clone();
    let app = App::start(a.get(1).cloned(), Arc::new(move |e| {
        let mut l = sink.lock().unwrap();
        l.0 += 1;
        let n = l.0;
        l.1.push((n, e));
        if l.1.len() > 500 { l.1.remove(0); }
    }))?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    println!("ponte em http://127.0.0.1:{port}");
    for sock in listener.incoming().flatten() {
        let (app, log) = (app.clone(), log.clone());
        std::thread::spawn(move || {
            let mut r = BufReader::new(sock);
            loop {
                let (mut line, mut len, mut trusted) = (String::new(), 0, false);
                if r.read_line(&mut line).unwrap_or(0) == 0 { return }
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" { break }
                    let h = h.to_ascii_lowercase();
                    if let Some(v) = h.strip_prefix("content-length:") { len = v.trim().parse().unwrap_or(0) }
                    trusted |= h.starts_with("x-fotograma:");
                }
                let mut body = vec![0; len];
                if r.read_exact(&mut body).is_err() { return }
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let (status, extra, out) = match path.as_str() {
                    _ if !trusted => ("403 Forbidden", String::new(), vec![]),
                    "/events" => {
                        let after = v["after"].as_u64().unwrap_or(0);
                        let l = log.lock().unwrap();
                        ("200 OK", String::new(), json!({ "seq": l.0, "events": l.1.iter().filter(|e| e.0 > after).map(|e| &e.1).collect::<Vec<_>>() }).to_string().into_bytes())
                    }
                    "/frame" => match app.next_preview(v["after"].as_u64().unwrap_or(0)) {
                        Some(f) => ("200 OK", format!("X-Frame: {} {} {}\r\n", f.seq, f.width, f.height), f.data.to_vec()),
                        None => ("204 No Content", String::new(), vec![]),
                    },
                    p => match app.call(p.trim_start_matches('/'), v) {
                        Ok(v) => ("200 OK", String::new(), v.to_string().into_bytes()),
                        Err(e) => ("400 Bad Request", String::new(), json!(e).to_string().into_bytes()),
                    },
                };
                let s = r.get_mut();
                if write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}\r\n", out.len()).and_then(|_| s.write_all(&out)).is_err() { return }
            }
        });
    }
    Ok(())
}
