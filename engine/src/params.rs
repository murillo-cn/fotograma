//! Parâmetros do shader, na ordem do `cbuffer Params` de pipeline.hlsl. Iguais no Direct3D e no Metal.

use crate::grade::{Geometry, Grade};
use crate::proto::{Color, Transfer};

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

pub const PARAMS: usize = 12 * 4 + 32;

#[allow(clippy::too_many_arguments)]
pub fn constants(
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
