//! App web: a página abre em um endereço HTTPS comum e fala direto com este PC
//! por um canal de dados WebRTC, sem servidor de sinalização e sem aviso de
//! certificado. O QR leva o endereço, a impressão digital do certificado e a
//! chave; com isso a página monta sozinha a "resposta" que o PC daria.
//!
//! Nada aqui depende do Windows, para o mesmo código ser testado com o Safari.

use std::collections::VecDeque;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use str0m::crypto::dtls::DtlsCert;
use str0m::crypto::Fingerprint;
use str0m::channel::ChannelId;
use str0m::ice::IceCreds;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcConfig};

pub const PORT: u16 = 47804;
/// Nome fixo do PC no ICE; o segredo é a chave do QR, usada como senha.
const UFRAG: &str = "fotograma";
/// Primeira mensagem do celular: chave e identificador do aparelho.
const OPEN: u8 = 0x30;
const MAX_MESSAGE: usize = 16 * 1024 * 1024;
pub type Parcel = (u8, Vec<u8>);

/// Um celular autenticado. O canal fecha quando ele some.
pub struct Session {
    pub id: String,
    pub from: SocketAddr,
    pub inbox: mpsc::Receiver<Parcel>,
    pub outbox: mpsc::Sender<Parcel>,
}

struct Peer {
    rtc: Rtc,
    user: String,
    local: SocketAddr,
    from: SocketAddr,
    channel: Option<ChannelId>,
    partial: Vec<u8>,
    waiting: VecDeque<Vec<u8>>,
    link: Option<(mpsc::Sender<Parcel>, mpsc::Receiver<Parcel>)>,
    heard: Instant,
}

pub fn serve(cert: Vec<u8>, key: Vec<u8>, token: String, host: impl Fn() -> Option<Ipv4Addr> + Send + 'static, on_session: impl Fn(Session) + Send + 'static) -> Result<(), String> {
    let raw = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None).map_err(|e| e.to_string())?;
    let _ = raw.set_recv_buffer_size(4 << 20); // um quadro-chave chega em rajada
    raw.bind(&SocketAddr::from(([0, 0, 0, 0], PORT)).into()).map_err(|e| format!("Porta {PORT} em uso: {e}"))?;
    let socket: UdpSocket = raw.into();
    let cert = DtlsCert { certificate: cert, private_key: key };
    std::thread::Builder::new().name("fotograma-rtc".into()).spawn(move || {
        let mut peer: Option<Peer> = None;
        let mut buf = vec![0u8; 65536];
        loop {
            let wait = match peer.as_mut().map(|p| p.turn(&socket, &token, &on_session)) {
                Some(Ok(t)) => t,
                Some(Err(_)) => { peer = None; continue }
                None => Duration::from_millis(500),
            };
            let _ = socket.set_read_timeout(Some(wait.max(Duration::from_millis(1))));
            // Esvazia o que já chegou antes de voltar a transmitir.
            let mut first = true;
            for _ in 0..64 {
                if !first { let _ = socket.set_nonblocking(true); }
                let got = socket.recv_from(&mut buf);
                if !first { let _ = socket.set_nonblocking(false); }
                first = false;
                let Ok((n, from)) = got else { break }; // inclui o aviso do Windows de porta fechada do outro lado
                let data = &buf[..n];
                if let Some(user) = caller(data, &token) {
                    if peer.as_ref().is_none_or(|p| p.user != user) {
                        peer = host().or(Some(Ipv4Addr::LOCALHOST)).and_then(|h| Peer::new(&cert, &token, user, SocketAddr::from((h, PORT)), from).ok());
                    }
                }
                if let Some(p) = peer.as_mut() {
                    if p.input(from, data).is_err() { peer = None; }
                }
                if let Some(p) = peer.as_mut() {
                    if p.turn(&socket, &token, &on_session).is_err() { peer = None; }
                }
            }
        }
    }).map_err(|e| e.to_string())?;
    Ok(())
}

/// Nome do celular em um pedido STUN assinado com a chave do QR; `None` se não for um.
fn caller(m: &[u8], token: &str) -> Option<String> {
    if m.len() < 20 || m[..2] != [0, 1] || m[4..8] != [0x21, 0x12, 0xA4, 0x42] { return None; }
    let (mut at, mut user) = (20, None);
    while at + 4 <= m.len() {
        let (kind, len) = (u16::from_be_bytes([m[at], m[at + 1]]), u16::from_be_bytes([m[at + 2], m[at + 3]]) as usize);
        let value = m.get(at + 4..at + 4 + len)?;
        match kind {
            0x0006 => user = std::str::from_utf8(value).ok()?.strip_prefix(UFRAG)?.strip_prefix(':').map(str::to_string),
            0x0008 => {
                let mut signed = m[..at].to_vec();
                signed[2..4].copy_from_slice(&((at + 24 - 20) as u16).to_be_bytes());
                let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, token.as_bytes());
                return ring::hmac::verify(&key, &signed, value).ok().and(user);
            }
            _ => {}
        }
        at += 4 + len.div_ceil(4) * 4;
    }
    None
}

impl Peer {
    fn new(cert: &DtlsCert, token: &str, user: String, local: SocketAddr, from: SocketAddr) -> Result<Self, String> {
        // O certificado do celular é novo a cada visita; quem o autentica é a chave do QR.
        let mut rtc = RtcConfig::new()
            .set_crypto_provider(Arc::new(str0m_rust_crypto::default_provider()))
            .set_dtls_cert(cert.clone())
            .set_ice_lite(true)
            .set_fingerprint_verification(false)
            .set_local_ice_credentials(IceCreds { ufrag: UFRAG.into(), pass: token.into() })
            .build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(|e| e.to_string())?);
        let mut api = rtc.direct_api();
        api.set_remote_ice_credentials(IceCreds { ufrag: user.clone(), pass: String::new() });
        // A biblioteca exige um valor mesmo com a verificação desligada.
        api.set_remote_fingerprint(Fingerprint { hash_func: "sha-256".into(), bytes: vec![0; 32] });
        api.start_dtls(false).map_err(|e| e.to_string())?;
        api.start_sctp(false);
        Ok(Self { rtc, user, local, from, channel: None, partial: vec![], waiting: VecDeque::new(), link: None, heard: Instant::now() })
    }

    fn input(&mut self, from: SocketAddr, data: &[u8]) -> Result<(), String> {
        let Ok(contents) = data.try_into() else { return Ok(()) };
        let input = Input::Receive(Instant::now(), Receive { proto: Protocol::Udp, source: from, destination: self.local, contents });
        if !self.rtc.accepts(&input) { return Ok(()); }
        self.heard = Instant::now();
        self.from = from;
        self.rtc.handle_input(input).map_err(|e| e.to_string())
    }

    /// Envia o que há para enviar e diz quanto esperar. Erro encerra a conexão.
    fn turn(&mut self, socket: &UdpSocket, token: &str, on_session: &impl Fn(Session)) -> Result<Duration, String> {
        if !self.rtc.is_alive() || self.heard.elapsed() > Duration::from_secs(8) { return Err("sem resposta".into()); }
        if let Some((_, outbox)) = &self.link {
            loop {
                match outbox.try_recv() {
                    Ok((0xFF, _)) | Err(mpsc::TryRecvError::Disconnected) => { self.rtc.disconnect(); return Err("encerrado".into()); }
                    Ok((kind, body)) => { let mut m = vec![kind]; m.extend(body); self.waiting.push_back(m); }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
        }
        while let (Some(id), Some(m)) = (self.channel, self.waiting.front()) {
            if !self.rtc.channel(id).ok_or("canal fechado")?.write(true, m).map_err(|e| e.to_string())? { break; }
            self.waiting.pop_front();
        }
        self.rtc.handle_input(Input::Timeout(Instant::now())).map_err(|e| e.to_string())?;
        loop {
            match self.rtc.poll_output().map_err(|e| e.to_string())? {
                Output::Transmit(t) => { let _ = socket.send_to(&t.contents, t.destination); }
                // 5 ms: tempo máximo que um controle espera para sair.
                Output::Timeout(t) => return Ok(t.saturating_duration_since(Instant::now()).min(Duration::from_millis(5))),
                Output::Event(Event::ChannelOpen(id, _)) => self.channel = Some(id),
                Output::Event(Event::ChannelClose(_)) => return Err("a página foi fechada".into()),
                Output::Event(Event::ChannelData(d)) => self.data(&d.data, token, on_session)?,
                Output::Event(_) => {}
            }
        }
    }

    /// Cada pedaço começa com 1 se for o último da mensagem.
    fn data(&mut self, piece: &[u8], token: &str, on_session: &impl Fn(Session)) -> Result<(), String> {
        let (&last, body) = piece.split_first().ok_or("mensagem vazia")?;
        if self.partial.len() + body.len() > MAX_MESSAGE { return Err("mensagem grande demais".into()); }
        self.partial.extend_from_slice(body);
        if last == 0 { return Ok(()); }
        let mut m = std::mem::take(&mut self.partial);
        if m.is_empty() { return Err("mensagem vazia".into()); }
        let kind = m.remove(0);
        if let Some((inbox, _)) = &self.link {
            return inbox.send((kind, m)).map_err(|_| "encerrado".into());
        }
        let id = (kind == OPEN).then(|| m.strip_prefix(token.as_bytes())).flatten().ok_or("chave errada")?;
        let id: String = id.iter().map(|&b| b as char).filter(char::is_ascii_alphanumeric).take(32).collect();
        let ((to_link, inbox), (outbox, from_link)) = (mpsc::channel(), mpsc::channel());
        self.link = Some((to_link, from_link));
        on_session(Session { id, from: self.from, inbox, outbox });
        Ok(())
    }
}

impl Session {
    pub fn next(&self) -> io::Result<Parcel> {
        self.inbox.recv_timeout(Duration::from_secs(6)).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => io::Error::new(io::ErrorKind::TimedOut, "O celular parou de responder"),
            _ => io::Error::new(io::ErrorKind::UnexpectedEof, "A página foi fechada no celular"),
        })
    }
}
