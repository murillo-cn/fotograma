//! Renderizador Metal, com a mesma interface do Direct3D (`../gpu.rs`). Os
//! shaders saem do mesmo pipeline.hlsl; ver `shaders/gerar-metal.sh`.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::Arc;

use crate::grade::{half, Geometry, Grade, Lut};
use crate::params::constants;
pub use crate::params::{Dest, Slot};
use crate::proto::Color;

const SHADERS: [&str; 4] = [
    include_str!("../../shaders/metal/vs_main.metal"), include_str!("../../shaders/metal/ps_develop.metal"),
    include_str!("../../shaders/metal/ps_y.metal"), include_str!("../../shaders/metal/ps_uv.metal"),
];

extern "C" {
    fn fg_gpu_new(sources: *const *const c_char, name: *mut c_char, err: *mut c_char) -> *mut c_void;
    fn fg_gpu_failed(g: *mut c_void) -> bool;
    fn fg_release(p: *mut c_void);
    fn fg_lut(g: *mut c_void, half: *const u16, n: u32) -> *mut c_void;
    fn fg_curves(g: *mut c_void, rgba: *const f32);
    fn fg_upload_memory(g: *mut c_void, data: *const u8, w: u32, h: u32, ten: bool);
    fn fg_upload_picture(g: *mut c_void, picture: *mut c_void, ten: bool) -> c_int;
    #[allow(clippy::too_many_arguments)]
    fn fg_develop(g: *mut c_void, slot: c_int, w: u32, h: u32, params: *const f32, bytes: usize, curves: bool, tech: *mut c_void, look: *mut c_void);
    #[allow(clippy::too_many_arguments)]
    fn fg_read(g: *mut c_void, slot: c_int, compare: f32, comparing: bool, dest: c_int, w: u32, h: u32, out: *mut u8, err: *mut c_char) -> c_int;
}

/// Objeto do lado nativo, solto junto com o dono.
pub struct Native(pub(crate) *mut c_void);
unsafe impl Send for Native {}
unsafe impl Sync for Native {}
impl Drop for Native {
    fn drop(&mut self) {
        unsafe { fg_release(self.0) }
    }
}

/// Texto que o lado nativo preenche.
pub(crate) struct Text([c_char; 512]);
impl Text {
    pub fn new() -> Self {
        Self([0; 512])
    }
    pub fn ptr(&mut self) -> *mut c_char {
        self.0.as_mut_ptr()
    }
    pub fn get(&self) -> String {
        unsafe { CStr::from_ptr(self.0.as_ptr()) }.to_string_lossy().into_owned()
    }
}

#[derive(Debug)]
pub struct Error(String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
type Result<T> = std::result::Result<T, Error>;

#[derive(Clone)]
pub struct Gpu {
    native: Arc<Native>,
    pub name: String,
    pub software: bool,
}

impl Gpu {
    pub fn new() -> std::result::Result<Self, String> {
        let sources = SHADERS.map(|s| CString::new(s).unwrap());
        let (mut name, mut err) = (Text::new(), Text::new());
        let p = unsafe { fg_gpu_new(sources.each_ref().map(|s| s.as_ptr()).as_ptr(), name.ptr(), err.ptr()) };
        if p.is_null() {
            return Err(format!("Metal indisponível: {}", err.get()));
        }
        Ok(Self { native: Arc::new(Native(p)), name: name.get(), software: false })
    }

    pub fn lost(&self) -> bool {
        unsafe { fg_gpu_failed(self.native.0) }
    }
}

/// Um quadro saído do decoder.
pub enum Source<'a> {
    /// CVPixelBuffer do VideoToolbox.
    Picture(&'a Native),
    /// NV12/P010 compacto em memória (padrão de teste).
    Memory(&'a [u8]),
}

pub struct Renderer {
    pub gpu: Gpu,
    input: ((u32, u32), bool),
    sizes: [(u32, u32); 3],
    luts: HashMap<String, (Native, u32)>,
    curves: Option<Vec<f32>>,
    seed: f32,
}

impl Renderer {
    pub fn new(gpu: Gpu) -> std::result::Result<Self, String> {
        Ok(Self { gpu, input: ((0, 0), false), sizes: [(0, 0); 3], luts: HashMap::new(), curves: None, seed: 0.0 })
    }

    fn native(&self) -> *mut c_void {
        self.gpu.native.0
    }

    /// Registra uma LUT; `None` remove.
    pub fn set_lut(&mut self, id: &str, lut: Option<&Lut>) -> std::result::Result<(), String> {
        self.luts.remove(id);
        let Some(l) = lut else { return Ok(()) };
        let texels: Vec<u16> = l.data.iter().map(|v| half(*v)).collect();
        assert_eq!(texels.len(), (l.size * l.size * l.size * 4) as usize);
        let t = unsafe { fg_lut(self.native(), texels.as_ptr(), l.size) };
        if t.is_null() {
            return Err("Sem memória de vídeo para a LUT".into());
        }
        self.luts.insert(id.into(), (Native(t), l.size));
        Ok(())
    }

    pub fn has_lut(&self, id: &str) -> bool {
        self.luts.contains_key(id)
    }

    pub fn upload(&mut self, src: Source, w: u32, h: u32, ten: bool) -> Result<()> {
        match src {
            Source::Memory(data) => {
                assert!(data.len() >= (w * h * if ten { 2 } else { 1 }) as usize * 3 / 2);
                unsafe { fg_upload_memory(self.native(), data.as_ptr(), w, h, ten) }
            }
            Source::Picture(p) => {
                let r = unsafe { fg_upload_picture(self.native(), p.0, ten) };
                if r != 0 {
                    return Err(Error(format!("quadro do decoder ({r})")));
                }
            }
        }
        self.input = ((w, h), ten);
        Ok(())
    }

    /// Revela o quadro atual em um dos alvos internos.
    pub fn develop(&mut self, slot: Slot, grade: &Grade, geo: &Geometry, color: Color) -> Result<()> {
        let baked = grade.bake_curves();
        if let Some(c) = baked.as_ref().filter(|c| self.curves.as_ref() != Some(c)) {
            assert_eq!(c.len(), 4096);
            unsafe { fg_curves(self.native(), c.as_ptr()) };
            self.curves = Some(c.clone());
        }
        let find = |id: &Option<String>| id.as_ref().and_then(|i| self.luts.get(i));
        let (tech, look) = (find(&grade.lut_technical), find(&grade.lut_creative));
        self.seed = (self.seed + 0.618) % 1.0;
        let p = constants(grade, geo, color, self.input.0, self.input.1, slot == Slot::Bypass, tech.map(|t| t.1), look.map(|t| t.1), baked.is_some(), self.seed);
        let ptr = |t: Option<&(Native, u32)>| t.map_or(std::ptr::null_mut(), |t| t.0 .0);
        unsafe { fg_develop(self.native(), slot as c_int, geo.width, geo.height, p.as_ptr(), size_of_val(&p), baked.is_some(), ptr(tech), ptr(look)) };
        self.sizes[slot as usize] = (geo.width, geo.height);
        Ok(())
    }

    /// Converte para NV12 e entrega os bytes compactos em `out`.
    /// `compare`: mostra a versão sem ajustes à esquerda de `split` (0..1).
    pub fn read(&mut self, slot: Slot, compare: Option<f32>, dest: Dest, w: u32, h: u32, out: &mut [u8]) -> Result<()> {
        assert!(out.len() >= (w * h * 3 / 2) as usize);
        let mut err = Text::new();
        let r = unsafe { fg_read(self.native(), slot as c_int, compare.unwrap_or(0.0), compare.is_some(), dest as c_int, w, h, out.as_mut_ptr(), err.ptr()) };
        if r == 0 { Ok(()) } else { Err(Error(err.get())) }
    }

    pub fn output_size(&self, slot: Slot) -> (u32, u32) {
        self.sizes[slot as usize]
    }
}
