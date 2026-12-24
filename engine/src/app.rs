//! Comandos da interface e persistência local. Nada sai do computador.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::engine::{Engine, EventSink, Look, Monitor, PreviewFrame};
use crate::grade::{Framing, Grade, Lut};
use crate::record::Recorder;
use crate::{identity, looks, proto, web};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preset {
    id: String,
    name: String,
    /// Impressão digital do aparelho; vazio vale para todos.
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    builtin: bool,
    grade: Grade,
    #[serde(default)]
    framing: Option<Framing>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct DeviceLook {
    grade: Grade,
    framing: Framing,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    devices: std::collections::BTreeMap<String, DeviceLook>,
    monitor: Monitor,
    record_dir: Option<PathBuf>,
    /// Preferências da janela (scopes, guias); opacas para o motor.
    ui: Value,
}

impl Default for Settings {
    fn default() -> Self {
        Self { devices: Default::default(), monitor: Default::default(), record_dir: None, ui: json!({}) }
    }
}

struct Inner {
    settings: Settings,
    device: Option<String>,
    look: Look,
    recording: Option<std::time::Instant>,
}

pub struct App {
    engine: Engine,
    inner: Arc<Mutex<Inner>>,
    dirty: Arc<AtomicBool>,
    history: Arc<Mutex<Map<String, Value>>>,
    dir: PathBuf,
}

/// Endereço público do app web (pasta `engine/web`). Vazio: a página sai deste PC, com aviso de certificado.
const WEB_APP: &str = "https://fotograma-chi.vercel.app/";
/// Sempre a versão mais nova publicada; o nome do arquivo não muda entre versões.
pub const APK: &str = "https://github.com/murillo-cn/fotograma/releases/latest/download/Fotograma-android.apk";
/// Aparelho "nenhum": ajustes feitos antes de conectar.
const DEFAULT_DEVICE: &str = "default";
const STICKY: [&str; 16] = ["approve", "pairing", "connected", "disconnected", "searching", "hello", "state", "stats", "decoder", "decodeError", "gpu", "codecs", "listening", "fatal", "usb", "camera"];

impl App {
    pub fn start(address: Option<String>, sink: EventSink) -> Result<Arc<Self>, String> {
        let dir = identity::data_dir();
        for d in ["presets", "luts"] {
            std::fs::create_dir_all(dir.join(d)).map_err(|e| e.to_string())?;
        }
        let settings: Settings = std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let base = settings.devices.get(DEFAULT_DEVICE).cloned().unwrap_or_default();
        let look = Look { grade: base.grade.sanitized(), framing: base.framing.sanitized(), monitor: Monitor { compare: None, ..settings.monitor.clone() } };
        let inner = Arc::new(Mutex::new(Inner { settings, device: None, look, recording: None }));
        let history: Arc<Mutex<Map<String, Value>>> = Default::default();
        let slot: Arc<Mutex<Option<Arc<App>>>> = Default::default();
        let events: EventSink = {
            let (history, slot) = (history.clone(), slot.clone());
            Arc::new(move |e: Value| {
                let kind = e["event"].as_str().unwrap_or_default().to_string();
                {
                    let mut h = history.lock().unwrap();
                    match kind.as_str() {
                        "connected" => ["disconnected", "searching", "stats", "decodeError", "approve", "pairing"].iter().for_each(|k| { h.remove(*k); }),
                        "disconnected" => ["connected", "hello", "state", "stats", "decoder", "decodeError", "approve", "pairing"].iter().for_each(|k| { h.remove(*k); }),
                        "decoder" => { h.remove("decodeError"); }
                        _ => {}
                    }
                    if STICKY.contains(&kind.as_str()) {
                        h.insert(kind.clone(), e.clone());
                    }
                }
                let connected = (kind == "connected").then(|| e["fingerprint"].as_str().map(str::to_string)).flatten();
                sink(e);
                if let (Some(fp), Some(app)) = (connected, slot.lock().unwrap().clone()) {
                    app.switch_device(fp);
                    sink(json!({ "event": "look", "data": app.look_json() }));
                }
            })
        };
        let engine = Engine::start(address, events)?;
        let app = Arc::new(Self { engine, inner, dirty: Default::default(), history, dir });
        app.apply();
        *slot.lock().unwrap() = Some(app.clone());
        let weak = Arc::downgrade(&app);
        std::thread::Builder::new().name("fotograma-save".into()).spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            let Some(app) = weak.upgrade() else { return };
            app.save();
        }).unwrap();
        Ok(app)
    }

    pub fn next_preview(&self, after: u64) -> Option<PreviewFrame> {
        self.engine.next_preview(after, Duration::from_millis(500))
    }

    /// Evento vindo da casca (ex.: registro da webcam), guardado como os demais.
    pub fn remember(&self, e: Value) {
        if let Some(k) = e["event"].as_str() {
            self.history.lock().unwrap().insert(k.into(), e.clone());
        }
    }

    /// Grava em disco se algo mudou; troca atômica para nunca corromper.
    pub fn save(&self) {
        if self.dirty.swap(false, Ordering::SeqCst) {
            let data = serde_json::to_vec_pretty(&self.inner.lock().unwrap().settings).unwrap();
            if write_atomic(&self.dir.join("settings.json"), &data).is_err() {
                self.dirty.store(true, Ordering::SeqCst);
            }
        }
    }

    fn switch_device(&self, fingerprint: String) {
        {
            let mut i = self.inner.lock().unwrap();
            let saved = i.settings.devices.get(&fingerprint).cloned();
            i.device = Some(fingerprint);
            if let Some(d) = saved {
                i.look.grade = d.grade.sanitized();
                i.look.framing = d.framing.sanitized();
            }
        }
        self.apply();
    }

    /// Envia o visual atual ao motor e marca para salvar.
    fn apply(&self) {
        let look = {
            let mut i = self.inner.lock().unwrap();
            let key = i.device.clone().unwrap_or(DEFAULT_DEVICE.into());
            let look = i.look.clone();
            i.settings.devices.insert(key, DeviceLook { grade: look.grade.clone(), framing: look.framing.clone() });
            i.settings.monitor = look.monitor.clone();
            look
        };
        for id in [&look.grade.lut_technical, &look.grade.lut_creative].into_iter().flatten() {
            if !self.engine.has_lut(id) {
                if let Ok(l) = self.load_lut(id) {
                    self.engine.set_lut(id, Some(l));
                }
            }
        }
        self.engine.set_look(look);
        self.dirty.store(true, Ordering::SeqCst);
    }

    fn look_json(&self) -> Value {
        let i = self.inner.lock().unwrap();
        json!({ "grade": i.look.grade, "framing": i.look.framing, "monitor": i.look.monitor })
    }

    fn lut_path(&self, id: &str) -> Result<PathBuf, String> {
        // `id` vira nome de arquivo e chega de presets importados.
        if id.is_empty() || id.len() > 120 || id.starts_with('.') || id.chars().any(|c| matches!(c, '/' | '\\' | ':' | '\0'..='\x1f' | '*' | '?' | '"' | '<' | '>' | '|')) {
            return Err("Nome de LUT inválido".into());
        }
        Ok(self.dir.join("luts").join(format!("{id}.cube")))
    }

    fn load_lut(&self, id: &str) -> Result<Lut, String> {
        if let Some(l) = looks::lut(id) {
            return Ok(l);
        }
        let raw = std::fs::read(self.lut_path(id)?).map_err(|_| format!("LUT \"{id}\" não encontrada"))?;
        Lut::parse(&String::from_utf8_lossy(&raw))
    }

    fn lut_names(&self) -> Vec<String> {
        names(&self.dir.join("luts"), "cube")
    }

    fn preset_files(&self) -> Vec<Preset> {
        names(&self.dir.join("presets"), "json").iter()
            .filter_map(|n| serde_json::from_slice(&std::fs::read(self.dir.join("presets").join(format!("{n}.json"))).ok()?).ok())
            .collect()
    }

    fn presets(&self) -> Vec<Preset> {
        let device = self.inner.lock().unwrap().device.clone();
        let mut all = builtin_presets();
        all.extend(self.preset_files().into_iter().filter(|p| p.device.is_none() || p.device == device));
        all
    }

    fn save_preset(&self, p: &Preset) -> Result<(), String> {
        write_atomic(&self.dir.join("presets").join(format!("{}.json", p.id)), &serde_json::to_vec_pretty(p).unwrap()).map_err(|e| e.to_string())
    }

    fn pairing(&self) -> Value {
        let host = proto::local_ipv4().map(|i| i.to_string());
        let (name, t) = (identity::computer_name(), &self.engine.token);
        let qr = |text: &str| {
            qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M).ok()
                .map(|c| c.render::<qrcode::render::svg::Color>().min_dimensions(240, 240).quiet_zone(true).build())
        };
        let app = host.as_ref().map(|h| format!("fotograma://pair?h={h}&p={}&fp={}&t={t}", proto::LISTEN_PORT, self.engine.fingerprint));
        // O que vem depois do # nunca chega ao site: a chave só existe no QR, no celular e neste PC.
        let site = Some(std::env::var("FOTOGRAMA_WEB").unwrap_or_else(|_| WEB_APP.into())).filter(|s| !s.is_empty());
        let page = host.as_ref().map(|h| match &site {
            Some(s) => format!("{s}#h={h}&p={}&fp={}&t={t}", crate::rtc::PORT, self.engine.fingerprint),
            None => format!("https://{h}:{}/?t={t}", web::PORT),
        });
        json!({ "host": host, "pc": name, "app": { "url": app, "svg": app.as_deref().and_then(qr) }, "apk": { "url": APK, "svg": qr(APK) }, "webApp": site.is_some(), "browser": { "url": page, "svg": page.as_deref().and_then(qr) } })
    }

    /// Porta única entre interface e motor.
    pub fn call(&self, command: &str, args: Value) -> Result<Value, String> {
        let text = |k: &str| args[k].as_str().map(str::to_string);
        let need = |k: &str| text(k).filter(|s| !s.trim().is_empty()).ok_or(format!("Falta \"{k}\""));
        let parse = |v: &Value| -> Result<Grade, String> { serde_json::from_value::<Grade>(v.clone()).map(Grade::sanitized).map_err(|e| e.to_string()) };
        Ok(match command {
            "snapshot" => {
                let i = self.inner.lock().unwrap();
                let (ui, rec, dir) = (i.settings.ui.clone(), i.recording.map(|t| t.elapsed().as_secs()), record_dir(&i.settings));
                drop(i);
                json!({ "events": self.history.lock().unwrap().values().cloned().collect::<Vec<_>>(), "look": self.look_json(), "presets": self.presets(),
                        "luts": self.lut_names(), "lutPacks": looks::groups(), "ui": ui, "recording": rec, "recordDir": dir })
            }
            "control" => json!(self.engine.send_control(&json!({ "set": args["set"] }).to_string())),
            "focusPoint" => json!(self.engine.focus_point(args["x"].as_f64().unwrap_or(0.5) as f32, args["y"].as_f64().unwrap_or(0.5) as f32)),
            "connect" => { self.engine.connect_to(text("address").filter(|a| !a.trim().is_empty()).map(|a| proto::parse_address(&a)).transpose()?); Value::Null }
            "reconnect" => { self.engine.reconnect(); Value::Null }
            "approve" => { self.history.lock().unwrap().remove("approve"); self.engine.approve(args["ok"].as_bool() == Some(true)); Value::Null }
            "phones" => json!(identity::phones().iter().map(|p| json!({ "fingerprint": p.fingerprint, "name": p.name, "address": p.address })).collect::<Vec<_>>()),
            "forget" => { identity::forget(&need("fingerprint")?); self.engine.reconnect(); Value::Null }
            "pairing" => self.pairing(),
            "testPattern" => { self.engine.set_test_pattern(args["on"].as_bool() == Some(true)); Value::Null }
            "previewSize" => { self.engine.set_preview_size(args["w"].as_u64().unwrap_or(0) as u32, args["h"].as_u64().unwrap_or(0) as u32); Value::Null }
            "look" => {
                {
                    let mut i = self.inner.lock().unwrap();
                    if args["grade"].is_object() { i.look.grade = parse(&args["grade"])?; }
                    if args["framing"].is_object() { i.look.framing = serde_json::from_value::<Framing>(args["framing"].clone()).map_err(|e| e.to_string())?.sanitized(); }
                    if args["monitor"].is_object() { i.look.monitor = serde_json::from_value(args["monitor"].clone()).map_err(|e| e.to_string())?; }
                }
                self.apply();
                Value::Null
            }
            "ui" => { self.inner.lock().unwrap().settings.ui = args["ui"].clone(); self.dirty.store(true, Ordering::SeqCst); Value::Null }
            "lutImport" => {
                let mut id: String = need("name")?.trim_end_matches(".cube").trim_end_matches(".CUBE").chars().filter(|c| c.is_alphanumeric() || " -_()+,.".contains(*c)).take(100).collect();
                id = id.trim_matches([' ', '.']).to_string();
                if looks::exists(&id) { id += " (importada)"; }
                let body = need("text")?;
                let lut = Lut::parse(&body)?;
                let path = self.lut_path(&id)?;
                write_atomic(&path, body.as_bytes()).map_err(|e| e.to_string())?;
                // Mesmo nome com outro conteúdo: nome novo evita a versão em cache na GPU.
                self.engine.set_lut(&id, Some(lut));
                json!({ "id": id, "luts": self.lut_names() })
            }
            "lutDelete" => {
                let id = need("id")?;
                std::fs::remove_file(self.lut_path(&id)?).map_err(|e| e.to_string())?;
                self.engine.set_lut(&id, None);
                json!(self.lut_names())
            }
            "presetSave" => {
                let i = self.inner.lock().unwrap();
                let device = if args["perDevice"].as_bool() == Some(true) { i.device.clone() } else { None };
                let framing = (args["withFraming"].as_bool() == Some(true)).then(|| i.look.framing.clone());
                let p = Preset { id: new_id(), name: need("name")?.chars().take(60).collect(), device, builtin: false, grade: i.look.grade.clone(), framing };
                drop(i);
                self.save_preset(&p)?;
                json!(self.presets())
            }
            "presetDelete" => {
                let id = need("id")?;
                let found = self.preset_files().into_iter().any(|p| p.id == id);
                if !found { return Err("Preset não encontrado".into()); }
                std::fs::remove_file(self.dir.join("presets").join(format!("{id}.json"))).map_err(|e| e.to_string())?;
                json!(self.presets())
            }
            // O arquivo leva as LUTs junto, para abrir igual em outro computador.
            "presetExport" => {
                let id = need("id")?;
                let p = self.presets().into_iter().find(|p| p.id == id).ok_or("Preset não encontrado")?;
                let mut luts = Map::new();
                for l in [&p.grade.lut_technical, &p.grade.lut_creative].into_iter().flatten() {
                    if let Ok(t) = std::fs::read(self.lut_path(l)?) { luts.insert(l.clone(), json!(String::from_utf8_lossy(&t))); }
                }
                json!({ "fotograma": 1, "name": p.name, "grade": p.grade, "framing": p.framing, "luts": luts })
            }
            "presetImport" => {
                let v: Value = serde_json::from_str(&need("text")?).map_err(|_| "O arquivo não é um preset do Fotograma")?;
                if v["fotograma"] != 1 { return Err("O arquivo não é um preset do Fotograma".into()); }
                let grade = parse(&v["grade"])?;
                let framing = v["framing"].is_object().then(|| serde_json::from_value::<Framing>(v["framing"].clone()).map(Framing::sanitized)).transpose().map_err(|e| e.to_string())?;
                for (id, body) in v["luts"].as_object().into_iter().flatten() {
                    let (path, body) = (self.lut_path(id)?, body.as_str().unwrap_or_default());
                    Lut::parse(body)?;
                    if !path.exists() { write_atomic(&path, body.as_bytes()).map_err(|e| e.to_string())?; }
                }
                self.save_preset(&Preset { id: new_id(), name: v["name"].as_str().unwrap_or("Importado").chars().take(60).collect(), device: None, builtin: false, grade, framing })?;
                json!({ "presets": self.presets(), "luts": self.lut_names() })
            }
            "recordDir" => { self.inner.lock().unwrap().settings.record_dir = Some(PathBuf::from(need("path")?)); self.dirty.store(true, Ordering::SeqCst); Value::Null }
            "recordStart" => {
                let (original, graded) = (args["original"].as_bool() == Some(true), args["graded"].as_bool() == Some(true));
                if !original && !graded { return Err("Escolha o que gravar".into()); }
                let mut i = self.inner.lock().unwrap();
                let dir = record_dir(&i.settings);
                self.engine.start_recording(Recorder::new(&dir, need("stamp")?.chars().filter(|c| c.is_ascii_alphanumeric() || " -_".contains(*c)).collect(), original, graded)?)?;
                i.recording = Some(std::time::Instant::now());
                Value::Null
            }
            "recordStop" => {
                self.inner.lock().unwrap().recording = None;
                let r = self.engine.stop_recording().ok_or("Nenhuma gravação em andamento")?;
                let dropped = r.dropped.load(Ordering::Relaxed);
                let encoder = r.encoder.lock().unwrap().clone();
                let (files, error) = r.finish();
                json!({ "files": files, "error": error, "dropped": dropped, "encoder": encoder })
            }
            other => return Err(format!("Comando desconhecido: {other}")),
        })
    }
}

fn record_dir(s: &Settings) -> PathBuf {
    s.record_dir.clone().unwrap_or_else(|| crate::identity::videos_dir())
}

fn new_id() -> String {
    format!("p{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros())
}

fn names(dir: &Path, ext: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

fn builtin_presets() -> Vec<Preset> {
    let make = |id: &str, name: &str, grade: Grade| Preset { id: id.into(), name: name.into(), device: None, builtin: true, grade, framing: None };
    let d = Grade::default;
    vec![
        make("neutral", "Neutral", d()),
        make("natural", "Natural", Grade { contrast: 0.06, vibrance: 0.15, shadows: 0.12, highlights: -0.15, sharpness: 0.12, ..d() }),
        make("cinematic", "Cinematic", Grade {
            exposure: -0.1, contrast: 0.1, saturation: 0.9, highlights: -0.35, shadows: 0.1, vignette: 0.18, temperature: 0.06,
            curves: [vec![[0.0, 0.035], [0.25, 0.22], [0.7, 0.74], [1.0, 0.965]], vec![[0.0, 0.0], [0.3, 0.285], [0.75, 0.77], [1.0, 1.0]], vec![], vec![[0.0, 0.02], [0.3, 0.315], [0.75, 0.73], [1.0, 0.97]]],
            ..d()
        }),
        make("studio", "Studio", Grade { exposure: 0.15, contrast: 0.12, whites: 0.12, blacks: -0.12, vibrance: 0.1, sharpness: 0.28, denoise: 0.15, ..d() }),
        make("warm", "Warm", Grade { temperature: 0.28, tint: 0.04, contrast: 0.05, vibrance: 0.15, shadows: 0.12, highlights: -0.1, ..d() }),
        make("meeting", "Reunião", Grade { exposure: 0.12, shadows: 0.22, highlights: -0.2, vibrance: 0.08, sharpness: 0.18, denoise: 0.12, ..d() }),
        make("skin", "Pele suave", Grade { contrast: -0.06, shadows: 0.15, highlights: -0.12, denoise: 0.35, sharpness: 0.05, temperature: 0.05, ..look("Retrato suave", 0.6) }),
        make("lowlight", "Pouca luz", Grade { exposure: 0.55, shadows: 0.3, blacks: -0.1, denoise: 0.5, saturation: 0.95, ..d() }),
        make("backlight", "Contraluz", Grade { exposure: 0.3, shadows: 0.45, highlights: -0.5, contrast: 0.06, ..d() }),
        make("vivid", "Vibrante", Grade { contrast: 0.16, vibrance: 0.4, saturation: 1.06, sharpness: 0.2, ..d() }),
        make("podcast", "Podcast", Grade { shadows: -0.06, vignette: 0.22, sharpness: 0.18, ..look("Estilo Alexa", 0.9) }),
        make("interview", "Entrevista", Grade { highlights: -0.15, shadows: 0.1, sharpness: 0.12, ..look("Estilo Venice", 1.0) }),
        make("documentary", "Documentário", Grade { contrast: 0.04, sharpness: 0.15, ..look("Estilo Blackmagic", 0.85) }),
        make("blockbuster", "Blockbuster", Grade { vignette: 0.15, highlights: -0.15, ..look("Teal e laranja", 0.8) }),
        make("filmprint", "Película", Grade { highlights: -0.12, shadows: 0.1, vignette: 0.12, ..look("Cópia de cinema", 0.85) }),
        make("portrait", "Retrato", Grade { shadows: 0.1, sharpness: 0.1, ..look("Retrato quente", 0.9) }),
        make("golden", "Fim de tarde", Grade { highlights: -0.1, ..look("Hora dourada", 0.85) }),
        make("neon", "Neon", Grade { vibrance: 0.25, vignette: 0.18, ..look("Noturno tungstênio", 1.0) }),
        make("night", "Noite", Grade { exposure: -0.15, vignette: 0.2, ..look("Noite azul", 0.8) }),
        make("vintage", "Vintage", Grade { vignette: 0.25, sharpness: 0.0, ..look("Super 8", 0.9) }),
        make("pastel", "Pastel", Grade { exposure: 0.1, ..look("Pastel", 0.9) }),
        make("bw", "Preto e branco", look("P&B clássico", 1.0)),
        make("noir", "Noir", Grade { contrast: 0.2, blacks: -0.15, vignette: 0.4, ..look("P&B clássico", 1.0) }),
    ]
}

fn look(lut: &str, intensity: f32) -> Grade {
    Grade { lut_creative: Some(lut.into()), lut_intensity: intensity, ..Grade::default() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn builtin_presets_use_existing_luts() {
        for p in super::builtin_presets() {
            assert!(p.grade.lut_creative.iter().all(|l| crate::looks::lut(l).is_some()), "{}", p.name);
            assert_eq!(p.grade, p.grade.clone().sanitized(), "{}", p.name);
        }
    }
}
