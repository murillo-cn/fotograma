//! uso: receptor <saida.h264> [ip deste computador]   (imprime o endereço do app web e o que recebe)
#[path = "../../../engine/src/rtc.rs"]
mod rtc;
use std::io::Write;

fn main() {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let cert = rcgen::CertificateParams::new(vec!["receptor".into()]).unwrap().self_signed(&key).unwrap().der().to_vec();
    let fp: String = ring::digest::digest(&ring::digest::SHA256, &cert).as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let token = "0123456789abcdef0123456789abcdef";
    let host = std::env::args().nth(2).and_then(|h| h.parse().ok());
    let (tx, rx) = std::sync::mpsc::channel();
    rtc::serve(cert, key.serialize_der(), token.into(), move || host, move |s| { let _ = tx.send(s); }).unwrap();
    println!("#h={}&p={}&fp={fp}&t={token}", host.unwrap_or(std::net::Ipv4Addr::LOCALHOST), rtc::PORT);
    let mut out = std::fs::File::create(std::env::args().nth(1).unwrap()).unwrap();
    for s in rx {
        println!("conectado {} {}", s.id, s.from);
        let (mut frames, mut bytes) = (0, 0);
        loop {
            match s.next() {
                Ok((0x11, f)) => { frames += 1; bytes += f.len(); out.write_all(&f[11..]).unwrap(); if frames % 30 == 0 { let _ = s.outbox.send((0x20, 0i64.to_le_bytes().to_vec())); println!("quadros {frames} bytes {bytes}"); } }
                Ok((0x10, c)) => println!("config {}x{}", u16::from_le_bytes([c[1], c[2]]), u16::from_le_bytes([c[3], c[4]])),
                Ok((1, h)) => { println!("hello {}", String::from_utf8_lossy(&h)); let _ = s.outbox.send((0x20, 0i64.to_le_bytes().to_vec())); }
                Ok((0x21, _)) => println!("pong"),
                Ok(_) => {}
                Err(e) => { println!("fim: {e}"); break; }
            }
        }
    }
}
