//! Renderizador D3D11. O quadro decodificado fica na GPU do decoder até o NV12
//! final; só a leitura de volta para a webcam virtual passa pela CPU.

use std::collections::HashMap;

use windows::core::{s, Interface, PCSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::{IMFDXGIDeviceManager, MFCreateDXGIDeviceManager};

use crate::grade::{half, Geometry, Grade, Lut};
use crate::proto::{Color, Transfer};

const SHADER: &str = include_str!("../shaders/pipeline.hlsl");
type Result<T> = windows::core::Result<T>;

/// Dispositivo D3D11 compartilhado entre decoder, processamento e gravação.
#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub manager: IMFDXGIDeviceManager,
    pub name: String,
    pub software: bool,
}

impl Gpu {
    pub fn new() -> std::result::Result<Self, String> {
        unsafe { Self::create() }.map_err(|e| format!("Direct3D 11 indisponível: {e}"))
    }

    unsafe fn create() -> Result<Self> {
        let flags = D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        let make = |adapter: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE, flags: D3D11_CREATE_DEVICE_FLAG| -> Result<(ID3D11Device, ID3D11DeviceContext)> {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(adapter, kind, HMODULE::default(), flags, Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            Ok((device.unwrap(), context.unwrap()))
        };
        // Em notebooks com duas GPUs, a dedicada (NVIDIA/AMD) vem primeiro.
        let fast = CreateDXGIFactory1::<IDXGIFactory6>()
            .and_then(|f| f.EnumAdapterByGpuPreference::<IDXGIAdapter>(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE))
            .and_then(|a| make(Some(&a), D3D_DRIVER_TYPE_UNKNOWN, flags));
        let (device, context) = fast
            .or_else(|_| make(None, D3D_DRIVER_TYPE_HARDWARE, flags))
            .or_else(|_| make(None, D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_BGRA_SUPPORT))?;
        if let Ok(m) = device.cast::<ID3D11Multithread>() {
            let _ = m.SetMultithreadProtected(true); // o decoder usa threads próprias
        }
        let desc = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()?;
        let name = String::from_utf16_lossy(&desc.Description).split('\0').next().unwrap_or_default().to_string();
        let mut token = 0;
        let mut manager = None;
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.unwrap();
        manager.ResetDevice(&device, token)?;
        Ok(Self { device, context, manager, software: desc.VendorId == 0x1414, name })
    }

    pub fn lost(&self) -> bool {
        unsafe { self.device.GetDeviceRemovedReason().is_err() }
    }
}

/// Um quadro saído do decoder.
pub enum Source<'a> {
    /// Fatia de uma textura NV12/P010 do decoder.
    Texture(&'a ID3D11Texture2D, u32),
    /// NV12/P010 compacto em memória (decoder por software, padrão de teste).
    Memory(&'a [u8]),
}

struct Image {
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    srv: ID3D11ShaderResourceView,
    size: (u32, u32),
}

struct Plane {
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    staging: ID3D11Texture2D,
}

struct Target {
    size: (u32, u32),
    y: Plane,
    uv: Plane,
}

struct Input {
    size: (u32, u32),
    ten: bool,
    from_gpu: bool,
    y: ID3D11Texture2D,
    c: Option<ID3D11Texture2D>,
    y_srv: ID3D11ShaderResourceView,
    c_srv: ID3D11ShaderResourceView,
}

pub struct Renderer {
    pub gpu: Gpu,
    vs: ID3D11VertexShader,
    develop: ID3D11PixelShader,
    ps_y: ID3D11PixelShader,
    ps_uv: ID3D11PixelShader,
    linear: ID3D11SamplerState,
    trilinear: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
    params: ID3D11Buffer,
    split: ID3D11Buffer,
    input: Option<Input>,
    images: [Option<Image>; 3],
    targets: [Option<Target>; 2],
    luts: HashMap<String, (ID3D11ShaderResourceView, u32)>,
    curves: Option<(Vec<f32>, ID3D11ShaderResourceView)>,
    seed: f32,
    /// O driver não lê NV12/P010 direto em shaders: passa pela memória.
    no_planar: bool,
    bounce: Option<(ID3D11Texture2D, (u32, u32, bool))>,
}

/// Qual variação da imagem desenhar; cada uma tem seu alvo RGBA16F.
#[derive(Clone, Copy, PartialEq)]
pub enum Slot {
    Output = 0,
    Preview = 1,
    Bypass = 2,
}

/// Para onde vai o NV12.
#[derive(Clone, Copy)]
pub enum Dest {
    Camera = 0,
    Preview = 1,
}

impl Renderer {
    pub fn new(gpu: Gpu) -> std::result::Result<Self, String> {
        unsafe {
            let d = &gpu.device;
            let (vs, dev, y, uv) = (
                compile(s!("vs_main"), s!("vs_5_0"))?, compile(s!("ps_develop"), s!("ps_5_0"))?,
                compile(s!("ps_y"), s!("ps_5_0"))?, compile(s!("ps_uv"), s!("ps_5_0"))?,
            );
            let build = || -> Result<Self> {
                let (mut v, mut a, mut b, mut c) = (None, None, None, None);
                d.CreateVertexShader(&vs, None, Some(&mut v))?;
                d.CreatePixelShader(&dev, None, Some(&mut a))?;
                d.CreatePixelShader(&y, None, Some(&mut b))?;
                d.CreatePixelShader(&uv, None, Some(&mut c))?;
                let sampler = |filter| -> Result<ID3D11SamplerState> {
                    let mut s = None;
                    d.CreateSamplerState(&D3D11_SAMPLER_DESC {
                        Filter: filter, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default()
                    }, Some(&mut s))?;
                    Ok(s.unwrap())
                };
                let cbuffer = |size: usize| -> Result<ID3D11Buffer> {
                    let mut b = None;
                    d.CreateBuffer(&D3D11_BUFFER_DESC {
                        ByteWidth: size as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default()
                    }, None, Some(&mut b))?;
                    Ok(b.unwrap())
                };
                let mut raster = None;
                d.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() }, Some(&mut raster))?;
                Ok(Self {
                    vs: v.unwrap(), develop: a.unwrap(), ps_y: b.unwrap(), ps_uv: c.unwrap(),
                    linear: sampler(D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT)?, trilinear: sampler(D3D11_FILTER_MIN_MAG_MIP_LINEAR)?,
                    raster: raster.unwrap(), params: cbuffer(PARAMS * 4)?, split: cbuffer(16)?,
                    input: None, images: [None, None, None], targets: [None, None], luts: HashMap::new(), curves: None, seed: 0.0, no_planar: false, bounce: None,
                    gpu: gpu.clone(),
                })
            };
            build().map_err(|e| format!("Pipeline de imagem: {e}"))
        }
    }

    /// Registra uma LUT; `None` remove.
    pub fn set_lut(&mut self, id: &str, lut: Option<&Lut>) -> std::result::Result<(), String> {
        self.luts.remove(id);
        let Some(l) = lut else { return Ok(()) };
        let texels: Vec<u16> = l.data.iter().map(|v| half(*v)).collect();
        let n = l.size;
        let desc = D3D11_TEXTURE3D_DESC {
            Width: n, Height: n, Depth: n, MipLevels: 1, Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default()
        };
        let init = D3D11_SUBRESOURCE_DATA { pSysMem: texels.as_ptr() as *const _, SysMemPitch: n * 8, SysMemSlicePitch: n * n * 8 };
        unsafe {
            let (mut tex, mut srv) = (None, None);
            self.gpu.device.CreateTexture3D(&desc, Some(&init), Some(&mut tex)).map_err(|e| e.to_string())?;
            self.gpu.device.CreateShaderResourceView(&tex.unwrap(), None, Some(&mut srv)).map_err(|e| e.to_string())?;
            self.luts.insert(id.into(), (srv.unwrap(), n));
        }
        Ok(())
    }

    pub fn has_lut(&self, id: &str) -> bool {
        self.luts.contains_key(id)
    }

    pub fn upload(&mut self, src: Source, w: u32, h: u32, ten: bool) -> Result<()> {
        unsafe {
            if let (Source::Texture(t, index), true) = (&src, self.no_planar) {
                let data = self.download(t, *index, w, h, ten)?;
                return self.upload(Source::Memory(&data), w, h, ten);
            }
            let from_gpu = matches!(src, Source::Texture(..));
            // A textura do decoder pode ter bordas (1088 linhas); a cópia recorta.
            if !matches!(&self.input, Some(i) if i.size == (w, h) && i.ten == ten && i.from_gpu == from_gpu) {
                match self.make_input(w, h, ten, from_gpu) {
                    Ok(i) => self.input = Some(i),
                    Err(_) if from_gpu => {
                        self.no_planar = true;
                        return self.upload(src, w, h, ten);
                    }
                    Err(e) => return Err(e),
                }
            }
            let i = self.input.as_ref().unwrap();
            let ctx = &self.gpu.context;
            match src {
                Source::Texture(t, index) => {
                    let area = D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
                    ctx.CopySubresourceRegion(&i.y, 0, 0, 0, 0, t, index, Some(&area));
                }
                Source::Memory(data) => {
                    let pitch = w * if ten { 2 } else { 1 };
                    let luma = (pitch * h) as usize;
                    assert!(data.len() >= luma * 3 / 2);
                    ctx.UpdateSubresource(&i.y, 0, None, data.as_ptr() as *const _, pitch, 0);
                    ctx.UpdateSubresource(i.c.as_ref().unwrap(), 0, None, data[luma..].as_ptr() as *const _, pitch, 0);
                }
            }
        }
        Ok(())
    }

    unsafe fn download(&mut self, src: &ID3D11Texture2D, index: u32, w: u32, h: u32, ten: bool) -> Result<Vec<u8>> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        src.GetDesc(&mut desc);
        let key = (desc.Width, desc.Height, ten);
        if self.bounce.as_ref().map(|b| b.1) != Some(key) {
            desc.ArraySize = 1;
            desc.MipLevels = 1;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut t = None;
            self.gpu.device.CreateTexture2D(&desc, None, Some(&mut t))?;
            self.bounce = Some((t.unwrap(), key));
        }
        let staging = &self.bounce.as_ref().unwrap().0;
        let ctx = &self.gpu.context;
        ctx.CopySubresourceRegion(staging, 0, 0, 0, 0, src, index, None);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let (row, pitch) = ((w * if ten { 2 } else { 1 }) as usize, m.RowPitch as usize);
        let mut out = Vec::with_capacity(row * h as usize * 3 / 2);
        let base = m.pData as *const u8;
        for y in (0..h as usize).chain((0..h as usize / 2).map(|y| key.1 as usize + y)) {
            out.extend_from_slice(std::slice::from_raw_parts(base.add(y * pitch), row));
        }
        ctx.Unmap(staging, 0);
        Ok(out)
    }

    unsafe fn make_input(&self, w: u32, h: u32, ten: bool, planar: bool) -> Result<Input> {
        let d = &self.gpu.device;
        let (fy, fc) = if ten { (DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM) } else { (DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM) };
        let bind = D3D11_BIND_SHADER_RESOURCE;
        let view = |t: &ID3D11Texture2D, f| -> Result<ID3D11ShaderResourceView> {
            let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: f, ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 } },
            };
            let mut v = None;
            d.CreateShaderResourceView(t, Some(&desc), Some(&mut v))?;
            Ok(v.unwrap())
        };
        let (y, c) = if planar {
            (texture(d, w, h, if ten { DXGI_FORMAT_P010 } else { DXGI_FORMAT_NV12 }, bind, false)?, None)
        } else {
            (texture(d, w, h, fy, bind, false)?, Some(texture(d, w / 2, h / 2, fc, bind, false)?))
        };
        let (y_srv, c_srv) = (view(&y, fy)?, view(c.as_ref().unwrap_or(&y), fc)?);
        Ok(Input { size: (w, h), ten, from_gpu: planar, y, c, y_srv, c_srv })
    }

    /// Revela o quadro atual em um dos alvos internos.
    pub fn develop(&mut self, slot: Slot, grade: &Grade, geo: &Geometry, color: Color) -> Result<()> {
        unsafe {
            let size = (geo.width, geo.height);
            if self.images[slot as usize].as_ref().map(|i| i.size) != Some(size) {
                let bind = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
                let tex = texture(&self.gpu.device, size.0, size.1, DXGI_FORMAT_R16G16B16A16_FLOAT, bind, true)?;
                let (mut rtv, mut srv) = (None, None);
                self.gpu.device.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
                self.gpu.device.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
                self.images[slot as usize] = Some(Image { tex, rtv: rtv.unwrap(), srv: srv.unwrap(), size });
            }
            let baked = grade.bake_curves();
            if let Some(c) = &baked {
                if self.curves.as_ref().map(|(k, _)| k) != Some(c) {
                    let desc = D3D11_TEXTURE2D_DESC {
                        Width: 1024, Height: 1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_IMMUTABLE,
                        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default()
                    };
                    let init = D3D11_SUBRESOURCE_DATA { pSysMem: c.as_ptr() as *const _, SysMemPitch: 1024 * 16, SysMemSlicePitch: 0 };
                    let (mut tex, mut srv) = (None, None);
                    self.gpu.device.CreateTexture2D(&desc, Some(&init), Some(&mut tex))?;
                    self.gpu.device.CreateShaderResourceView(&tex.unwrap(), None, Some(&mut srv))?;
                    self.curves = Some((c.clone(), srv.unwrap()));
                }
            }
            let input = self.input.as_ref().unwrap();
            let find = |id: &Option<String>| id.as_ref().and_then(|i| self.luts.get(i));
            let (tech, look) = (find(&grade.lut_technical), find(&grade.lut_creative));
            self.seed = (self.seed + 0.618) % 1.0;
            let p = constants(grade, geo, color, input.size, input.ten, slot == Slot::Bypass, tech.map(|t| t.1), look.map(|t| t.1), baked.is_some(), self.seed);
            let ctx = &self.gpu.context;
            ctx.UpdateSubresource(&self.params, 0, None, p.as_ptr() as *const _, 0, 0);
            self.begin(&self.images[slot as usize].as_ref().unwrap().rtv, size, &self.develop);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.params.clone())]));
            ctx.PSSetShaderResources(0, Some(&[
                Some(input.y_srv.clone()), Some(input.c_srv.clone()),
                self.curves.as_ref().filter(|_| baked.is_some()).map(|c| c.1.clone()), tech.map(|t| t.0.clone()), look.map(|t| t.0.clone()),
            ]));
            self.draw();
        }
        Ok(())
    }

    /// Converte para NV12 e entrega os bytes compactos em `out`.
    /// `compare`: mostra a versão sem ajustes à esquerda de `split` (0..1).
    pub fn read(&mut self, slot: Slot, compare: Option<f32>, dest: Dest, w: u32, h: u32, out: &mut [u8]) -> Result<()> {
        unsafe {
            let d = &self.gpu.device;
            if self.targets[dest as usize].as_ref().map(|t| t.size) != Some((w, h)) {
                let plane = |w, h, f| -> Result<Plane> {
                    let tex = texture(d, w, h, f, D3D11_BIND_RENDER_TARGET, false)?;
                    let mut rtv = None;
                    d.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    tex.GetDesc(&mut desc);
                    desc.Usage = D3D11_USAGE_STAGING;
                    desc.BindFlags = 0;
                    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                    let mut staging = None;
                    d.CreateTexture2D(&desc, None, Some(&mut staging))?;
                    Ok(Plane { tex, rtv: rtv.unwrap(), staging: staging.unwrap() })
                };
                self.targets[dest as usize] = Some(Target { size: (w, h), y: plane(w, h, DXGI_FORMAT_R8_UNORM)?, uv: plane(w / 2, h / 2, DXGI_FORMAT_R8G8_UNORM)? });
            }
            let ctx = &self.gpu.context;
            let a = self.images[slot as usize].as_ref().unwrap();
            let b = self.images[Slot::Bypass as usize].as_ref().filter(|_| compare.is_some()).unwrap_or(a);
            let lod = (a.size.0 as f32 / w as f32).log2().max(0.0);
            if lod > 0.0 {
                ctx.GenerateMips(&a.srv);
                if compare.is_some() {
                    ctx.GenerateMips(&b.srv);
                }
            }
            ctx.UpdateSubresource(&self.split, 0, None, [compare.unwrap_or(0.0), lod, 0.0, 0.0].as_ptr() as *const _, 0, 0);
            let t = self.targets[dest as usize].as_ref().unwrap();
            for (plane, size, ps) in [(&t.y, (w, h), &self.ps_y), (&t.uv, (w / 2, h / 2), &self.ps_uv)] {
                self.begin(&plane.rtv, size, ps);
                ctx.PSSetConstantBuffers(1, Some(&[Some(self.split.clone())]));
                ctx.PSSetShaderResources(0, Some(&[Some(a.srv.clone()), Some(b.srv.clone())]));
                self.draw();
                ctx.CopyResource(&plane.staging, &plane.tex);
            }
            ctx.Flush();
            let (luma, chroma) = out.split_at_mut((w * h) as usize);
            for (plane, rows, bytes) in [(&t.y, h, luma), (&t.uv, h / 2, chroma)] {
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&plane.staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                for (y, row) in bytes.chunks_exact_mut(w as usize).take(rows as usize).enumerate() {
                    std::ptr::copy_nonoverlapping((m.pData as *const u8).add(y * m.RowPitch as usize), row.as_mut_ptr(), w as usize);
                }
                ctx.Unmap(&plane.staging, 0);
            }
        }
        Ok(())
    }

    unsafe fn begin(&self, rtv: &ID3D11RenderTargetView, size: (u32, u32), ps: &ID3D11PixelShader) {
        let ctx = &self.gpu.context;
        ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None]));
        ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
        ctx.RSSetState(&self.raster);
        ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ctx.VSSetShader(&self.vs, None);
        ctx.PSSetShader(ps, None);
        ctx.PSSetSamplers(0, Some(&[Some(self.linear.clone()), Some(self.trilinear.clone())]));
    }

    unsafe fn draw(&self) {
        self.gpu.context.Draw(3, 0);
        self.gpu.context.OMSetRenderTargets(None, None);
    }

    pub fn output_size(&self, slot: Slot) -> (u32, u32) {
        self.images[slot as usize].as_ref().map(|i| { let _ = &i.tex; i.size }).unwrap_or((0, 0))
    }
}

unsafe fn compile(entry: PCSTR, target: PCSTR) -> std::result::Result<Vec<u8>, String> {
    let (mut code, mut errors) = (None, None);
    let r = D3DCompile(SHADER.as_ptr() as *const _, SHADER.len(), s!("pipeline.hlsl"), None, None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut errors));
    if let Err(e) = r {
        let detail = errors.map(|b| String::from_utf8_lossy(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())).into_owned()).unwrap_or_default();
        return Err(format!("Shader: {e} {detail}"));
    }
    let b = code.unwrap();
    Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec())
}

unsafe fn texture(d: &ID3D11Device, w: u32, h: u32, format: DXGI_FORMAT, bind: D3D11_BIND_FLAG, mips: bool) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w, Height: h, MipLevels: if mips { 4 } else { 1 }, ArraySize: 1, Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: bind.0 as u32,
        CPUAccessFlags: 0, MiscFlags: if mips { D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 } else { 0 },
    };
    let mut t = None;
    d.CreateTexture2D(&desc, None, Some(&mut t))?;
    Ok(t.unwrap())
}

const PARAMS: usize = 12 * 4 + 32;

#[allow(clippy::too_many_arguments)]
fn constants(
    g: &Grade, geo: &Geometry, color: Color, src: (u32, u32), ten: bool, bypass: bool,
    tech: Option<u32>, look: Option<u32>, curves: bool, seed: f32,
) -> [f32; PARAMS] {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    // P010 guarda os 10 bits no topo de 16; `unit` leva a amostra normalizada ao código.
    let (unit, k, max) = if ten { (65535.0 / 64.0, 4.0, 1023.0) } else { (255.0, 1.0, 255.0) };
    let (yo, ys, cs) = if color.full_range { (0.0, unit / max, unit / max) } else { (16.0 * k / unit, unit / (219.0 * k), unit / (224.0 * k)) };
    let (kr, kb) = if color.bt2020 { (0.2627, 0.0593) } else { (0.2126, 0.0722) };
    let transfer = match color.transfer { Transfer::Sdr => 0.0, Transfer::Hlg => 1.0, Transfer::AppleLog => 2.0 };
    let (tw, th) = (1.0 / src.0 as f32, 1.0 / src.1 as f32);
    let hsl = g.hsl.iter().flatten().any(|v| *v != 0.0);
    let dither = !bypass && (ten || *g != Grade::default());
    let rows: [[f32; 4]; 12] = [
        [geo.row0[0], geo.row0[1], geo.row0[2], 0.0],
        [geo.row1[0], geo.row1[1], geo.row1[2], 0.0],
        [tw, th, tw * 2.0, th * 2.0],
        [yo, ys, 128.0 * k / unit, cs],
        [kr, kb, transfer, flag(color.bt2020)],
        [flag(g.auto_convert), flag(tech.is_some()), flag(bypass), geo.width as f32 / geo.height as f32],
        [g.exposure, g.temperature, g.tint, g.contrast],
        [g.brightness, g.saturation, g.vibrance, g.gamma],
        [g.highlights, g.shadows, g.whites, g.blacks],
        [g.sharpness, g.denoise, g.vignette, g.vignette_feather],
        [look.map_or(0.0, |_| g.lut_intensity), tech.unwrap_or(2) as f32, look.unwrap_or(2) as f32, flag(curves)],
        [flag(dither), seed, flag(hsl), 0.0],
    ];
    let mut out = [0f32; PARAMS];
    out[..48].copy_from_slice(rows.as_flattened());
    for (i, band) in g.hsl.iter().enumerate() {
        out[48 + i * 4..51 + i * 4].copy_from_slice(band);
    }
    out
}
