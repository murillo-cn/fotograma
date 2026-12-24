//! Modo navegador: o PC serve uma página HTTPS que o celular abre pelo QR.
//! Alternativa sem instalação e com menos controles; usa o mesmo protocolo
//! binário do app nativo dentro de um WebSocket.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message as Ws, WebSocket};

use crate::identity::Identity;
use crate::proto::{Connection, Link, Message, Pairing, Sender, MAX_MESSAGE};

pub const PORT: u16 = 47803;
const PAGE: &str = include_str!("../web/index.html");
type Tls = StreamOwned<ServerConnection, TcpStream>;

pub struct WebLink {
    ws: WebSocket<Tls>,
    fingerprint: String,
    outbox: mpsc::Receiver<(u8, Vec<u8>)>,
    outbox_tx: mpsc::Sender<(u8, Vec<u8>)>,
}

/// Escuta celulares; cada um autenticado pelo token do QR vai para `on_link`.
pub fn serve(identity: &Identity, token: String, on_link: impl Fn(WebLink, String) + Send + Sync + 'static) -> Result<(), String> {
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key.clone()));
    let config = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(vec![identity.cert.clone()], key)
        .map_err(|e| e.to_string())?;
    let config = Arc::new(config);
    let listener = TcpListener::bind(("0.0.0.0", PORT)).map_err(|e| format!("Porta {PORT} em uso: {e}"))?;
    let on_link = Arc::new(on_link);
    std::thread::Builder::new().name("fotograma-web".into()).spawn(move || {
        for sock in listener.incoming().flatten() {
            let (config, token, on_link) = (config.clone(), token.clone(), on_link.clone());
            std::thread::spawn(move || {
                let from = sock.peer_addr().map(|a| a.to_string()).unwrap_or_default();
                if let Ok(Some(link)) = handle(sock, config, &token) {
                    on_link(link, from);
                }
            });
        }
    }).unwrap();
    Ok(())
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn handle(sock: TcpStream, config: Arc<ServerConfig>, token: &str) -> io::Result<Option<WebLink>> {
    sock.set_nodelay(true)?;
    sock.set_read_timeout(Some(Duration::from_secs(5)))?;
    let conn = ServerConnection::new(config).map_err(io::Error::other)?;
    let mut tls = StreamOwned::new(conn, sock);
    let mut request = Vec::new();
    let mut byte = [0u8; 1];
    while !request.ends_with(b"\r\n\r\n") {
        if request.len() > 16 * 1024 || tls.read(&mut byte)? == 0 {
            return Ok(None);
        }
        request.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&request).into_owned();
    let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
    let query = |k: &str| path.split_once('?').and_then(|(_, q)| q.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('='))).unwrap_or_default().to_string();
    let header = |k: &str| text.lines().find_map(|l| l.split_once(':').filter(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.trim().to_string()));
    let respond = |tls: &mut Tls, status: &str, body: &str| -> io::Result<()> {
        write!(tls, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}", body.len())?;
        tls.flush()
    };
    let route = path.split('?').next().unwrap_or("/");
    if !same(&query("t"), token) {
        respond(&mut tls, "403 Forbidden", "<meta charset=utf-8><body style='font:18px system-ui;background:#111;color:#ddd;padding:2em'>Código expirado. Escaneie de novo o QR no Fotograma.")?;
        return Ok(None);
    }
    match (route, header("Sec-WebSocket-Key")) {
        ("/ws", Some(key)) => {
            let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
            write!(tls, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n")?;
            tls.flush()?;
            tls.sock.set_read_timeout(Some(Duration::from_millis(15)))?;
            let mut limits = WebSocketConfig::default();
            limits.max_message_size = Some(MAX_MESSAGE);
            limits.max_frame_size = Some(MAX_MESSAGE);
            let id: String = query("id").chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect();
            let (outbox_tx, outbox) = mpsc::channel();
            Ok(Some(WebLink { ws: WebSocket::from_raw_socket(tls, Role::Server, Some(limits)), fingerprint: format!("web-{id}"), outbox, outbox_tx }))
        }
        ("/", _) => respond(&mut tls, "200 OK", PAGE).map(|_| None),
        _ => respond(&mut tls, "404 Not Found", "").map(|_| None),
    }
}

/// App web: o mesmo protocolo por WebRTC.
pub struct RtcLink {
    pub fingerprint: String,
    pub session: crate::rtc::Session,
}

impl Link for RtcLink {
    fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
    fn handshake(&mut self, _: &mut dyn FnMut(Pairing)) -> Result<Message, String> {
        self.read().map_err(|e| e.to_string())
    }
    fn sender(&self) -> Sender {
        Sender(self.session.outbox.clone())
    }
    fn read(&mut self) -> io::Result<Message> {
        Connection::decode(self.session.next()?)
    }
}

impl Link for WebLink {
    fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
    fn handshake(&mut self, _: &mut dyn FnMut(Pairing)) -> Result<Message, String> {
        self.read().map_err(|e| e.to_string()) // o token do QR já autenticou
    }
    fn sender(&self) -> Sender {
        Sender(self.outbox_tx.clone())
    }
    fn read(&mut self) -> io::Result<Message> {
        let idle = Instant::now();
        loop {
            while let Ok((kind, payload)) = self.outbox.try_recv() {
                if kind == 0xFF {
                    let _ = self.ws.close(None);
                    return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "Trocando de celular"));
                }
                let mut m = Vec::with_capacity(payload.len() + 1);
                m.push(kind);
                m.extend(payload);
                self.ws.send(Ws::Binary(m)).map_err(io::Error::other)?;
            }
            match self.ws.read() {
                Ok(Ws::Binary(mut b)) if !b.is_empty() => {
                    let kind = b.remove(0);
                    return Connection::decode((kind, b));
                }
                Ok(Ws::Close(_)) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "A página foi fechada no celular")),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(io::Error::other(e)),
            }
            if idle.elapsed() > Duration::from_secs(6) {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "O celular parou de responder"));
            }
        }
    }
}
