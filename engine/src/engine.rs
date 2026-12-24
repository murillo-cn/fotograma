//! O receptor: encontra o celular, mantém uma conexão segura, decodifica,
//! aplica a imagem na GPU e entrega à webcam virtual, ao preview e à gravação.

use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::gpu::{Dest, Gpu, Renderer, Slot, Source};
use crate::grade::{Framing, Grade, Lut};
use crate::proto::{self, Codec, Color, Link, Transfer};
use crate::record::Recorder;
use crate::{decoder, identity, nv12, shm, usb, web};

/// Tudo que o motor relata, como objetos JSON com o campo `event`.
pub type EventSink = Arc<dyn Fn(Value) + Send + Sync>;

const DISCONNECT: u8 = 0xFF;

enum Job {
    Config(proto::Config),
    Frame(proto::Frame),
    Lost,
}

enum Incoming {
    Native(TcpStream, SocketAddr, Instant),
    Web(Box<dyn proto::Link>, String),
}

/// Opções que afetam só o monitor ou só a saída, nunca o preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Monitor {
    /// Posição da divisão antes/depois, 0..1; `None` desliga.
    pub compare: Option<f32>,
    pub lut_on_preview: bool,
    pub lut_on_output: bool,
}

impl Default for Monitor {
    fn default() -> Self {
        Self { compare: None, lut_on_preview: true, lut_on_output: true }
    }
}

#[derive(Clone, Default)]
pub struct Look {
    pub grade: Grade,
    pub framing: Framing,
    pub monitor: Monitor,
}

#[derive(Clone)]
pub struct PreviewFrame {
    pub seq: u64,
    pub width: u32,
    pub height: u32,
    pub data: Arc<Vec<u8>>,
}

struct Shared {
    events: EventSink,
    test_pattern: AtomicBool,
    control: Mutex<Option<proto::Sender>>,
    target: Mutex<Option<String>>,
    shm: Mutex<shm::Shm>,
    approval: Mutex<Option<SyncSender<bool>>>,
    look: Mutex<Look>,
    luts: Mutex<HashMap<String, Arc<Lut>>>,
    recorder: Mutex<Option<Recorder>>,
    /// (largura, altura) máximas pedidas pela janela; zero = sem preview.
    preview_size: Mutex<(u32, u32)>,
    preview: Mutex<Option<PreviewFrame>>,
    preview_ready: Condvar,
    /// Geometria do último quadro exibido, para achar no sensor o ponto clicado.
    geometry: Mutex<Option<crate::grade::Geometry>>,
    /// Relógio do celular menos o do PC, em µs; `i64::MIN` até medir.
    clock_offset: AtomicI64,
    rtt_us: AtomicI64,
    dropped: AtomicU64,
    /// Quadros na fila do decoder.
    queued: AtomicI64,
    epoch: Instant,
}

impl Shared {
    fn emit(&self, v: Value) {
        (self.events)(v);
    }
    fn status(&self, text: &str) {
        self.emit(json!({ "event": "status", "text": text }));
    }
    fn now_us(&self) -> i64 {
        self.epoch.elapsed().as_micros() as i64
    }
    fn record(&self, f: impl FnOnce(&mut Recorder) -> Result<(), String>) {
        if let Some(r) = self.recorder.lock().unwrap().as_mut() {
            if let Err(e) = f(r) {
                self.emit(json!({ "event": "recordError", "text": e }));
            }
        }
    }
}

#[derive(Clone)]
pub struct Engine {
    shared: Arc<Shared>,
    pub token: String,
    pub fingerprint: String,
}

impl Engine {
    pub fn start(address: Option<String>, events: EventSink) -> Result<Self, String> {
        let shm = shm::Shm::create()?;
        let identity = identity::Identity::load_or_create().map_err(|e| format!("Não foi possível criar a identidade do PC: {e}"))?;
        let tls = identity.client_config()?;
        // Guardada, para o ícone na tela de início do celular continuar valendo.
        let token = identity::web_token()?;
        let fingerprint = identity.fingerprint.clone();
        let shared = Arc::new(Shared {
            events,
            test_pattern: AtomicBool::new(false),
            control: Mutex::new(None),
            target: Mutex::new(address),
            shm: Mutex::new(shm),
            approval: Mutex::new(None),
            look: Default::default(),
            luts: Default::default(),
            recorder: Default::default(),
            preview_size: Default::default(),
            preview: Default::default(),
            preview_ready: Condvar::new(),
            geometry: Mutex::new(None),
            clock_offset: AtomicI64::new(i64::MIN),
            rtt_us: AtomicI64::new(0),
            dropped: AtomicU64::new(0),
            queued: AtomicI64::new(0),
            epoch: Instant::now(),
        });

        // Celulares também podem discar para o PC: é assim que o QR funciona, e
        // resolve o caso do celular atrás de um roteador próprio.
        let (incoming_tx, incoming) = mpsc::channel::<Incoming>();
        let mut problems = Vec::new();
        match TcpListener::bind(("0.0.0.0", proto::LISTEN_PORT)) {
            Ok(listener) => {
                let tx = incoming_tx.clone();
                thread::Builder::new().name("fotograma-listen".into()).spawn(move || {
                    for sock in listener.incoming().flatten() {
                        if let Ok(from) = sock.peer_addr() {
                            let _ = tx.send(Incoming::Native(sock, from, Instant::now()));
                        }
                    }
                }).unwrap();
            }
            Err(e) => problems.push(format!("Porta {} em uso: {e}", proto::LISTEN_PORT)),
        }
        let rtc_tx = incoming_tx.clone();
        let tx = Mutex::new(incoming_tx);
        if let Err(e) = web::serve(&identity, token.clone(), move |link, from| {
            let _ = tx.lock().unwrap().send(Incoming::Web(Box::new(link), from));
        }) {
            problems.push(e);
        }
        if let Err(e) = crate::rtc::serve(identity.cert.to_vec(), identity.key.clone(), token.clone(), proto::local_ipv4, move |s| {
            let from = s.from.to_string();
            let _ = rtc_tx.send(Incoming::Web(Box::new(web::RtcLink { fingerprint: format!("web-{}", s.id), session: s }), from));
        }) {
            problems.push(e);
        }
        shared.emit(json!({ "event": "listening", "errors": problems }));

        let (tx, rx) = mpsc::sync_channel::<Job>(8);
        let skip = Arc::new(AtomicBool::new(false));
        {
            let (shared, skip) = (shared.clone(), skip.clone());
            thread::Builder::new().name("fotograma-video".into()).spawn(move || video_loop(rx, shared, skip)).unwrap();
        }
        {
            let (shared, token) = (shared.clone(), token.clone());
            thread::Builder::new().name("fotograma-net".into())
                .spawn(move || Network { shared, me: identity, tls, tx, skip, incoming, token }.run()).unwrap();
        }
        Ok(Self { shared, token, fingerprint })
    }

    /// Repassa um JSON de controle (`{"set": {...}}`) ao celular.
    pub fn send_control(&self, json: &str) -> bool {
        self.shared.control.lock().unwrap().as_ref().is_some_and(|s| s.send(proto::CONTROL, json.as_bytes()))
    }

    /// `x`,`y` vão de 0 a 1 na imagem exibida; o celular recebe o ponto na imagem original do sensor.
    pub fn focus_point(&self, x: f32, y: f32) -> bool {
        let Some(p) = self.shared.geometry.lock().unwrap().map(|g| g.source(x, y)) else { return false };
        self.send_control(&json!({ "focusPoint": { "x": p[0], "y": p[1] } }).to_string())
    }

    pub fn connect_to(&self, address: Option<String>) {
        *self.shared.target.lock().unwrap() = address;
        self.reconnect();
    }

    pub fn reconnect(&self) {
        if let Some(sender) = self.shared.control.lock().unwrap().as_ref() {
            sender.send(DISCONNECT, &[]);
        }
    }

    pub fn approve(&self, ok: bool) {
        if let Some(answer) = self.shared.approval.lock().unwrap().take() {
            let _ = answer.try_send(ok);
        }
    }

    pub fn set_test_pattern(&self, on: bool) {
        self.shared.test_pattern.store(on, Ordering::SeqCst);
    }

    pub fn set_look(&self, look: Look) {
        *self.shared.look.lock().unwrap() = look;
    }

    pub fn set_lut(&self, id: &str, lut: Option<Lut>) {
        let mut l = self.shared.luts.lock().unwrap();
        match lut {
            Some(v) => { l.insert(id.into(), Arc::new(v)); }
            None => { l.remove(id); }
        }
    }

    pub fn has_lut(&self, id: &str) -> bool {
        self.shared.luts.lock().unwrap().contains_key(id)
    }

    pub fn set_preview_size(&self, w: u32, h: u32) {
        *self.shared.preview_size.lock().unwrap() = (w.min(1920), h.min(1920));
    }

    /// Espera um quadro mais novo que `after`. A janela puxa quadros; se ela
    /// atrasar, pula para o atual em vez de acumular fila.
    pub fn next_preview(&self, after: u64, wait: Duration) -> Option<PreviewFrame> {
        let slot = self.shared.preview.lock().unwrap();
        let (slot, _) = self.shared.preview_ready.wait_timeout_while(slot, wait, |f| f.as_ref().is_none_or(|f| f.seq == after)).unwrap();
        slot.clone().filter(|f| f.seq != after)
    }

    pub fn start_recording(&self, recorder: Recorder) -> Result<(), String> {
        let mut slot = self.shared.recorder.lock().unwrap();
        if slot.is_some() {
            return Err("Já existe uma gravação em andamento".into());
        }
        *slot = Some(recorder);
        drop(slot);
        self.send_control(r#"{"keyframe":true}"#);
        Ok(())
    }

    pub fn stop_recording(&self) -> Option<Recorder> {
        self.shared.recorder.lock().unwrap().take()
    }
}

struct Network {
    shared: Arc<Shared>,
    me: identity::Identity,
    tls: Arc<rustls::ClientConfig>,
    tx: SyncSender<Job>,
    skip: Arc<AtomicBool>,
    incoming: Receiver<Incoming>,
    token: String,
}

/// Como a conexão foi aberta, o que define quem precisa autorizar.
#[derive(Clone, Copy, PartialEq)]
enum Route {
    Usb,
    Wifi,
    DialledIn,
    Browser,
}

impl Network {
    fn run(self) {
        let pc = identity::computer_name();
        let mut waiting = None;
        loop {
            let result = match waiting.take().or_else(|| self.next_incoming(Duration::ZERO)) {
                Some(Incoming::Web(link, from)) => self.receive(link, &from, Route::Browser),
                Some(Incoming::Native(sock, from, _)) => {
                    let from = from.to_string();
                    self.shared.status("Um celular está se conectando…");
                    proto::Connection::over(sock, self.tls.clone(), &pc).and_then(|c| self.receive(Box::new(c), &from, Route::DialledIn))
                }
                None => match self.find_phone(&pc) {
                    Some((conn, address, route)) => self.receive(Box::new(conn), &address, route),
                    None => Err(String::new()),
                },
            };
            let connected = self.shared.control.lock().unwrap().take().is_some();
            self.shared.clock_offset.store(i64::MIN, Ordering::Relaxed);
            if connected || result.as_ref().is_err_and(|e| !e.is_empty()) {
                let reason = plain(result.err().unwrap_or_else(|| "Desconectado".into()));
                let _ = self.tx.send(Job::Lost);
                self.shared.emit(json!({ "event": "disconnected", "reason": reason }));
            }
            waiting = self.next_incoming(Duration::from_millis(if connected { 300 } else { 1200 }));
        }
    }

    /// O celular desiste do handshake TLS em 5 s; conexões mais velhas são puladas.
    fn next_incoming(&self, wait: Duration) -> Option<Incoming> {
        let deadline = Instant::now() + wait;
        loop {
            match self.incoming.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok()? {
                Incoming::Native(_, _, at) if at.elapsed() > Duration::from_secs(4) => {}
                other => return Some(other),
            }
        }
    }

    /// Cabo, se ligado por FOTOGRAMA_USB (experimental), depois celulares pareados na
    /// rede, o último endereço que funcionou, e só então uma varredura.
    fn find_phone(&self, pc: &str) -> Option<(proto::Connection, String, Route)> {
        self.shared.emit(json!({ "event": "searching" }));
        let open = |address: &str| proto::Connection::open(address, self.tls.clone(), pc);
        let pinned = self.shared.target.lock().unwrap().clone();
        if let Some(address) = pinned {
            return match open(&address) {
                Ok(c) => Some((c, address, Route::Wifi)),
                Err(e) => { self.shared.status(&format!("{address}: {e}")); None }
            };
        }
        // Desligado até ser validado com aparelhos reais: o programa promete só Wi-Fi.
        if std::env::var_os("FOTOGRAMA_USB").is_some() {
            let android = usb::android(proto::DEFAULT_PORT);
            self.shared.emit(json!({ "event": "usb", "adb": android.installed, "unauthorized": android.unauthorized, "devices": android.addresses.len() }));
            for address in android.addresses {
                if let Ok(c) = open(&address) {
                    return Some((c, address, Route::Usb));
                }
            }
            for sock in usb::iphones(proto::DEFAULT_PORT) {
                if let Ok(c) = proto::Connection::over(sock, self.tls.clone(), pc) {
                    return Some((c, "USB".into(), Route::Usb));
                }
            }
        }
        let known = identity::phones();
        let found = proto::discover(Duration::from_millis(800));
        let paired = |f: &&proto::Found| known.iter().any(|k| !f.fingerprint_prefix.is_empty() && k.fingerprint.starts_with(&f.fingerprint_prefix));
        let mut order: Vec<String> = found.iter().filter(paired).map(|f| f.address.clone()).collect();
        order.extend(known.iter().filter(|k| !k.address.is_empty() && !k.address.starts_with("127.")).map(|k| k.address.clone()));
        order.extend(found.iter().map(|f| f.address.clone()));
        if order.is_empty() {
            order = proto::scan_subnet(proto::DEFAULT_PORT);
        }
        let mut seen = std::collections::HashSet::new();
        order.into_iter().filter(|a| seen.insert(a.clone())).find_map(|a| open(&a).ok().map(|c| (c, a, Route::Wifi)))
    }

    fn receive(&self, mut conn: Box<dyn Link>, address: &str, route: Route) -> Result<(), String> {
        let shared = &self.shared;
        let phone = conn.fingerprint().to_string();
        let known = identity::phones().into_iter().find(|p| p.fingerprint == phone);
        let expected = identity::verification_code(&self.me.fingerprint, &phone);
        let mut mismatch = false;
        let first = conn.handshake(&mut |p| match p {
            proto::Pairing::Waiting(code) => {
                // Um intermediário veria outros certificados e geraria outro código.
                mismatch = code != expected;
                shared.emit(json!({ "event": "pairing", "code": expected, "mismatch": mismatch }));
            }
        })?;
        if mismatch {
            return Err("Os códigos não batem: a conexão pode estar sendo interceptada".into());
        }
        let hello: Value = match &first {
            proto::Message::Hello(text) => serde_json::from_str(text).unwrap_or_default(),
            _ => return Err("O celular não se apresentou".into()),
        };
        let name = hello["device"].as_str().unwrap_or("Celular").chars().take(64).collect::<String>();
        let by_qr = route == Route::Browser || hello["token"].as_str() == Some(self.token.as_str());
        // Um aparelho desconhecido na rede só vira a sua webcam se você permitir aqui.
        if known.is_none() && !by_qr && route != Route::Usb {
            let (tx, answer) = mpsc::sync_channel(1);
            *shared.approval.lock().unwrap() = Some(tx);
            shared.emit(json!({ "event": "approve", "name": name, "address": address, "code": expected }));
            let ok = answer.recv_timeout(Duration::from_secs(90)).unwrap_or(false);
            *shared.approval.lock().unwrap() = None;
            if !ok {
                return Err(format!("{name} não foi autorizado neste PC"));
            }
        }
        *shared.control.lock().unwrap() = Some(conn.sender());
        let via = match route { Route::Usb => "USB", Route::Browser => "Navegador", _ => "Wi-Fi" };
        shared.emit(json!({ "event": "connected", "address": address, "fingerprint": phone, "name": name, "via": via }));
        // Endereço para reconectar: o anunciado pelo celular, se ele discou.
        let own = hello["address"].as_str().and_then(|a| proto::parse_address(a).ok());
        let reach = match route {
            Route::Wifi => address.to_string(),
            _ => own.or(known.map(|p| p.address)).unwrap_or_default(),
        };
        identity::remember(&identity::Phone { fingerprint: phone.clone(), name, address: if route == Route::Browser { String::new() } else { reach } });

        let ping = conn.sender();
        let mut last_ping = Instant::now() - Duration::from_secs(5);
        let mut config: Option<proto::Config> = None;
        let mut pending = Some(first);
        loop {
            if last_ping.elapsed() > Duration::from_secs(1) {
                ping.send(proto::PING, &shared.now_us().to_le_bytes());
                last_ping = Instant::now();
            }
            let message = match pending.take() {
                Some(m) => m,
                None => conn.read().map_err(|e| e.to_string())?,
            };
            match message {
                proto::Message::Hello(text) | proto::Message::State(text) => {
                    if let Ok(mut v) = serde_json::from_str::<Value>(&text) {
                        let kind = if v.get("lenses").is_some() { "hello" } else { "state" };
                        if let Some(o) = v.as_object_mut() {
                            o.remove("token");
                        }
                        shared.emit(json!({ "event": kind, "data": v }));
                    }
                }
                proto::Message::Config(c) => {
                    self.skip.store(false, Ordering::SeqCst);
                    shared.record(|r| r.reconfigure());
                    config = Some(c.clone());
                    self.tx.send(Job::Config(c)).map_err(|_| "decoder parado")?;
                }
                proto::Message::Frame(f) => {
                    if let Some(c) = &config {
                        // Gravação do original: antes de qualquer descarte do decoder.
                        shared.record(|r| r.encoded(c, f.rotation, &f.data, f.key, f.pts_us));
                    }
                    if self.skip.load(Ordering::SeqCst) {
                        if !f.key {
                            shared.dropped.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        self.skip.store(false, Ordering::SeqCst);
                    }
                    // Fila cheia = decodificação atrasada: pula para o próximo
                    // quadro-chave em vez de mostrar vídeo cada vez mais velho.
                    shared.queued.fetch_add(1, Ordering::Relaxed);
                    if let Err(TrySendError::Full(_)) = self.tx.try_send(Job::Frame(f)) {
                        shared.queued.fetch_sub(1, Ordering::Relaxed);
                        self.skip.store(true, Ordering::SeqCst);
                        shared.dropped.fetch_add(1, Ordering::Relaxed);
                        ping.send(proto::CONTROL, br#"{"keyframe":true}"#);
                    }
                }
                proto::Message::Pong(p) if p.len() >= 16 => {
                    let sent = i64::from_le_bytes(p[..8].try_into().unwrap());
                    let phone = i64::from_le_bytes(p[8..16].try_into().unwrap());
                    let now = shared.now_us();
                    let rtt = now - sent;
                    if (0..2_000_000).contains(&rtt) {
                        // A menor ida e volta recente dá a melhor estimativa do relógio.
                        let best = shared.rtt_us.load(Ordering::Relaxed);
                        if shared.clock_offset.load(Ordering::Relaxed) == i64::MIN || rtt <= best * 11 / 10 + 500 {
                            shared.clock_offset.store(phone - (sent + rtt / 2), Ordering::Relaxed);
                        }
                        shared.rtt_us.store(rtt, Ordering::Relaxed);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Estado da GPU e do decoder; vive só na thread de vídeo.
struct Video {
    shared: Arc<Shared>,
    renderer: Option<Renderer>,
    decoder: Option<decoder::Decoder>,
    config: Option<proto::Config>,
    /// Horários de captura enviados ao decoder e ainda não devolvidos.
    in_flight: std::collections::VecDeque<i64>,
    seq: u64,
    size: (u32, u32),
    gpu_time: Duration,
    /// Tempo de desenho do último quadro.
    cost: Duration,
    /// Quadros seguidos decodificados mas não desenhados por atraso.
    late: u32,
}

fn video_loop(rx: Receiver<Job>, shared: Arc<Shared>, skip: Arc<AtomicBool>) {
    if let Err(e) = decoder::init_thread() {
        shared.emit(json!({ "event": "fatal", "text": e }));
        return;
    }
    let mut v = Video { shared: shared.clone(), renderer: None, decoder: None, config: None, in_flight: Default::default(), seq: 0, size: (0, 0), gpu_time: Duration::ZERO, cost: Duration::ZERO, late: 0 };
    if let Err(e) = v.open_gpu() {
        shared.emit(json!({ "event": "fatal", "text": e }));
        return;
    }
    shared.emit(json!({ "event": "codecs", "h264": decoder::supports(Codec::H264), "hevc": decoder::supports(Codec::Hevc) }));

    let (mut frames, mut bytes, mut busy) = (0u32, 0usize, Duration::ZERO);
    let mut latency = Vec::new();
    let mut last_report = Instant::now();
    let mut pattern = Vec::new();
    let mut next_pattern = Instant::now();
    let mut showing_pattern = false;

    loop {
        let testing = shared.test_pattern.load(Ordering::Relaxed);
        if showing_pattern && !testing {
            shared.shm.lock().unwrap().clear();
        }
        showing_pattern = testing;
        let wait = if testing { next_pattern.saturating_duration_since(Instant::now()) } else { Duration::from_millis(200) };
        match rx.recv_timeout(wait) {
            Ok(Job::Config(c)) => {
                v.decoder = None;
                v.in_flight.clear();
                let ten = c.color.bits == 10;
                let gpu = v.renderer.as_ref().map(|r| r.gpu.clone());
                match gpu.ok_or("GPU indisponível".to_string()).and_then(|g| decoder::Decoder::new(c.codec, c.width, c.height, c.fps, ten, &g)) {
                    Ok(d) => {
                        shared.emit(json!({ "event": "decoder", "name": d.name, "stream": describe(&c) }));
                        v.decoder = Some(d);
                    }
                    // Windows sem o decoder HEVC: o celular passa sozinho para H.264, que todo PC lê.
                    Err(e) if c.codec == Codec::Hevc && decoder::supports(Codec::H264) => {
                        shared.status(&format!("{e}. Sem as \"Extensões de Vídeo HEVC\" do Windows, o celular usa H.264 de 8 bits."));
                        if let Some(s) = shared.control.lock().unwrap().as_ref() {
                            s.send(proto::CONTROL, br#"{"set":{"codec":"h264","profile":"sdr"}}"#);
                        }
                    }
                    Err(e) => shared.emit(json!({ "event": "decodeError", "codec": name(c.codec), "text": e })),
                }
                v.config = Some(c);
            }
            Ok(Job::Lost) => {
                v.decoder = None;
                v.config = None;
                if !testing {
                    shared.shm.lock().unwrap().clear();
                }
            }
            Ok(Job::Frame(f)) => {
                shared.queued.fetch_sub(1, Ordering::Relaxed);
                let started = Instant::now();
                bytes += f.data.len();
                match v.frame(&f, testing) {
                    Ok(done) => {
                        for pts in done {
                            frames += 1;
let offset = shared.clock_offset.load(Ordering::Relaxed);
                            if offset != i64::MIN {
                                latency.push((shared.now_us() + offset - pts) as f64 / 1000.0);
                            }
                        }
                    }
                    Err(e) => {
                        shared.status(&e);
                        skip.store(true, Ordering::SeqCst);
                        shared.control.lock().unwrap().as_ref().map(|s| s.send(proto::CONTROL, br#"{"keyframe":true}"#));
                        if v.renderer.as_ref().is_none_or(|r| r.gpu.lost()) {
                            v.recover();
                        }
                    }
                }
                busy += started.elapsed();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if testing && Instant::now() >= next_pattern {
            next_pattern = Instant::now().max(next_pattern + Duration::from_micros(33_333));
            let t = shared.epoch.elapsed();
            nv12::test_pattern(&mut pattern, 1920, 1080, t.as_secs_f32());
            if let Err(e) = v.show(Source::Memory(&pattern), 1920, 1080, 30, Color::default(), 0, t.as_micros() as i64) {
                shared.status(&e);
                v.recover();
            }
            if v.config.is_none() {
                frames += 1;
            }
        }
        let elapsed = last_report.elapsed();
        if elapsed >= Duration::from_secs(1) {
            if frames > 0 {
                let per = |d: Duration| round(d.as_secs_f64() * 1000.0 / frames as f64);
                latency.sort_by(f64::total_cmp);
                let median = latency.get(latency.len() / 2).copied().filter(|l| (0.0..5000.0).contains(l));
                let jitter = median.map(|m| latency[(latency.len() * 95 / 100).min(latency.len() - 1)] - m);
                shared.emit(json!({
                    "event": "stats", "fps": round(frames as f64 / elapsed.as_secs_f64()), "mbps": round(bytes as f64 * 8.0 / elapsed.as_secs_f64() / 1e6),
                    "processMs": per(busy), "gpuMs": per(v.gpu_time), "latencyMs": median.map(round), "jitterMs": jitter.map(round),
                    "rttMs": round(shared.rtt_us.load(Ordering::Relaxed) as f64 / 1000.0), "dropped": shared.dropped.load(Ordering::Relaxed),
                    "stream": v.config.as_ref().map(describe), "outWidth": v.size.0, "outHeight": v.size.1,
                    "recordDropped": shared.recorder.lock().unwrap().as_ref().map(|r| r.dropped.load(Ordering::Relaxed)),
                }));
            }
            (frames, bytes, busy) = (0, 0, Duration::ZERO);
            v.gpu_time = Duration::ZERO;
            latency.clear();
            last_report = Instant::now();
        }
    }
}

fn round(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn name(c: Codec) -> &'static str {
    match c { Codec::H264 => "H.264", Codec::Hevc => "HEVC" }
}

fn describe(c: &proto::Config) -> Value {
    json!({
        "codec": name(c.codec), "width": c.width, "height": c.height, "fps": c.fps, "bits": if c.color.bits == 10 { 10 } else { 8 },
        "transfer": match c.color.transfer { Transfer::Sdr => "SDR", Transfer::Hlg => "HLG", Transfer::AppleLog => "Apple Log" },
        "gamut": if c.color.bt2020 { "Rec.2020" } else { "Rec.709" }, "range": if c.color.full_range { "full" } else { "limited" },
    })
}

impl Video {
    fn open_gpu(&mut self) -> Result<(), String> {
        let r = Renderer::new(Gpu::new()?)?;
        self.shared.emit(json!({ "event": "gpu", "name": r.gpu.name, "software": r.gpu.software }));
        self.renderer = Some(r);
        Ok(())
    }

    /// Driver reiniciado ou GPU removida: recria tudo e pede um quadro-chave.
    fn recover(&mut self) {
        (self.decoder, self.renderer) = (None, None);
        self.in_flight.clear();
        thread::sleep(Duration::from_millis(500));
        if let Err(e) = self.open_gpu() {
            self.shared.status(&e);
            return;
        }
        if let (Some(c), Some(r)) = (&self.config, &self.renderer) {
            self.decoder = decoder::Decoder::new(c.codec, c.width, c.height, c.fps, c.color.bits == 10, &r.gpu).ok();
        }
    }

    fn frame(&mut self, f: &proto::Frame, hidden: bool) -> Result<Vec<i64>, String> {
        let (Some(d), Some(c)) = (self.decoder.as_mut(), self.config.clone()) else { return Ok(vec![]) };
        let pictures = if f.key && !starts_with_parameter_sets(&f.data, c.codec) && !c.csd.is_empty() {
            let mut input = Vec::with_capacity(c.csd.len() + f.data.len());
            input.extend_from_slice(&c.csd);
            input.extend_from_slice(&f.data);
            d.decode(&input, f.pts_us)?
        } else {
            d.decode(&f.data, f.pts_us)?
        };
        self.in_flight.push_back(f.pts_us);
        let mut done = Vec::new();
        for p in pictures {
            // Alguns decoders reescrevem o horário; os quadros saem na ordem de entrada.
            let at = self.in_flight.iter().position(|t| (t - p.pts_us).abs() <= 1).unwrap_or(0);
            let pts = self.in_flight.drain(..=at.min(self.in_flight.len().saturating_sub(1))).last().unwrap_or(p.pts_us);
            // GPU atrasada: decodifica (a referência é necessária) mas só desenha o mais novo.
            // Quadros que o Wi-Fi entregou juntos não contam, se desenhar todos cabe em um intervalo.
            let waiting = self.shared.queued.load(Ordering::Relaxed).max(0) as u32;
            if waiting >= 2 && self.cost * waiting > Duration::from_secs(1) / c.fps.max(1) && self.late < 5 {
                self.late += 1;
                self.shared.dropped.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            self.late = 0;
            if !hidden {
                self.show(p.source(), c.width, c.height, c.fps, c.color, f.rotation, pts)?;
            }
            done.push(pts);
        }
        Ok(done)
    }

    #[allow(clippy::too_many_arguments)]
    fn show(&mut self, src: Source, w: u32, h: u32, fps: u32, color: Color, rotation: u16, pts_us: i64) -> Result<(), String> {
        let started = Instant::now();
        let shared = self.shared.clone();
        let r = self.renderer.as_mut().ok_or("GPU indisponível")?;
        let mut look = shared.look.lock().unwrap().clone();
        for id in [&mut look.grade.lut_technical, &mut look.grade.lut_creative] {
            if let Some(i) = id.clone().filter(|i| !r.has_lut(i)) {
                match shared.luts.lock().unwrap().get(&i).cloned() {
                    Some(l) => r.set_lut(&i, Some(&l))?,
                    None => *id = None,
                }
            }
        }
        let without = |on: bool| if on { look.grade.clone() } else { Grade { lut_creative: None, ..look.grade.clone() } };
        let (output, monitor) = (without(look.monitor.lut_on_output), without(look.monitor.lut_on_preview));
        let geo = look.framing.geometry(w, h, rotation);
        let gpu = |e: crate::gpu::Error| format!("GPU: {e}");
        r.upload(src, w, h, color.bits == 10).map_err(gpu)?;
        r.develop(Slot::Output, &output, &geo, color).map_err(gpu)?;
        let mut result = Ok(());
        shared.shm.lock().unwrap().publish(geo.width as usize, geo.height as usize, fps, pts_us, |dst| {
            result = r.read(Slot::Output, None, Dest::Camera, geo.width, geo.height, dst).map_err(gpu);
            if result.is_ok() {
                shared.record(|rec| if rec.wants_graded() { rec.picture(dst, geo.width, geo.height, fps, pts_us) } else { Ok(()) });
            }
        });
        result?;
        self.size = (geo.width, geo.height);
        *shared.geometry.lock().unwrap() = Some(geo);

        let (mw, mh) = *shared.preview_size.lock().unwrap();
        if mw >= 16 && mh >= 16 {
            let slot = if output == monitor { Slot::Output } else {
                r.develop(Slot::Preview, &monitor, &geo, color).map_err(gpu)?;
                Slot::Preview
            };
            if look.monitor.compare.is_some() {
                r.develop(Slot::Bypass, &Grade { auto_convert: look.grade.auto_convert, ..Grade::default() }, &geo, color).map_err(gpu)?;
            }
            let s = (mw as f32 / geo.width as f32).min(mh as f32 / geo.height as f32).min(1.0);
            let even = |v: u32| ((v as f32 * s / 2.0).round() as u32 * 2).max(2);
            let (pw, ph) = (even(geo.width), even(geo.height));
            let mut data = vec![0u8; (pw * ph * 3 / 2) as usize];
            r.read(slot, look.monitor.compare, Dest::Preview, pw, ph, &mut data).map_err(gpu)?;
            self.seq += 1;
            *shared.preview.lock().unwrap() = Some(PreviewFrame { seq: self.seq, width: pw, height: ph, data: Arc::new(data) });
            shared.preview_ready.notify_all();
        }
        self.cost = started.elapsed();
        self.gpu_time += self.cost;
        Ok(())
    }
}

/// Encoders configurados para repetir SPS/PPS antes do IDR já os trazem.
fn starts_with_parameter_sets(au: &[u8], codec: Codec) -> bool {
    match (crate::mp4::nals(&au[..au.len().min(256)]).first().map(|n| n[0]), codec) {
        (Some(b), Codec::H264) => matches!(b & 0x1f, 7 | 9),
        (Some(b), Codec::Hevc) => matches!((b >> 1) & 0x3f, 32 | 35),
        _ => false,
    }
}

/// Erros de rede do sistema em palavras de quem usa.
fn plain(reason: String) -> String {
    let r = reason.to_lowercase();
    let is = |keys: &[&str]| keys.iter().any(|k| r.contains(k));
    if is(&["end of file", "eof", "close_notify", "reset", "aborted", "broken pipe", "os error 10053", "os error 10054"]) {
        "O celular encerrou a conexão".into()
    } else if is(&["timed out", "would block", "temporarily unavailable", "os error 10060", "os error 11)", "os error 35)"]) {
        "O celular parou de responder".into()
    } else {
        reason
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_parameter_sets() {
        assert!(starts_with_parameter_sets(&[0, 0, 0, 1, 0x67, 1], Codec::H264));
        assert!(!starts_with_parameter_sets(&[0, 0, 0, 1, 0x65, 1], Codec::H264));
        assert!(starts_with_parameter_sets(&[0, 0, 1, 0x40, 1], Codec::Hevc));
    }
}
