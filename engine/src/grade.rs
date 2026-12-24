//! Parâmetros de imagem: o que é salvo em presets e enviado ao shader.

use serde::{Deserialize, Serialize};

/// Ajustes não destrutivos. Zero (ou 1 para gamma/saturação) é neutro.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Grade {
    pub exposure: f32,    // EV, -4..4
    pub temperature: f32, // -1..1
    pub tint: f32,        // -1..1 (verde..magenta)
    pub contrast: f32,    // -1..1
    pub brightness: f32,  // -1..1
    pub saturation: f32,  // 0..2
    pub vibrance: f32,    // -1..1
    pub gamma: f32,       // 0.4..2.5
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub sharpness: f32,
    pub denoise: f32,
    pub vignette: f32,
    pub vignette_feather: f32,
    /// Pontos de controle (x, y) em 0..1: mestre, R, G, B.
    pub curves: [Vec<[f32; 2]>; 4],
    /// 8 faixas de matiz: [matiz, saturação, luminância], -1..1.
    pub hsl: [[f32; 3]; 8],
    pub lut_technical: Option<String>,
    pub lut_creative: Option<String>,
    pub lut_intensity: f32,
    /// Converte HLG/Apple Log para Rec.709 (com tone mapping). Desligado, o sinal segue plano.
    pub auto_convert: bool,
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            exposure: 0.0, temperature: 0.0, tint: 0.0, contrast: 0.0, brightness: 0.0, saturation: 1.0, vibrance: 0.0,
            gamma: 1.0, highlights: 0.0, shadows: 0.0, whites: 0.0, blacks: 0.0, sharpness: 0.0, denoise: 0.0,
            vignette: 0.0, vignette_feather: 0.6, curves: Default::default(), hsl: [[0.0; 3]; 8],
            lut_technical: None, lut_creative: None, lut_intensity: 1.0, auto_convert: true,
        }
    }
}

fn clamp(v: &mut f32, lo: f32, hi: f32, neutral: f32) {
    *v = if v.is_finite() { v.clamp(lo, hi) } else { neutral };
}

impl Grade {
    /// Presets vêm de arquivos de terceiros: nada fora da faixa chega ao shader.
    pub fn sanitized(mut self) -> Self {
        clamp(&mut self.exposure, -4.0, 4.0, 0.0);
        clamp(&mut self.saturation, 0.0, 2.0, 1.0);
        clamp(&mut self.gamma, 0.4, 2.5, 1.0);
        clamp(&mut self.lut_intensity, 0.0, 1.0, 1.0);
        clamp(&mut self.sharpness, 0.0, 1.0, 0.0);
        clamp(&mut self.denoise, 0.0, 1.0, 0.0);
        clamp(&mut self.vignette_feather, 0.0, 1.0, 0.6);
        for v in [
            &mut self.temperature, &mut self.tint, &mut self.contrast, &mut self.brightness, &mut self.vibrance,
            &mut self.highlights, &mut self.shadows, &mut self.whites, &mut self.blacks, &mut self.vignette,
        ] {
            clamp(v, -1.0, 1.0, 0.0);
        }
        self.hsl.iter_mut().flatten().for_each(|v| clamp(v, -1.0, 1.0, 0.0));
        for c in &mut self.curves {
            c.retain(|p| p.iter().all(|v| v.is_finite()));
            c.iter_mut().flatten().for_each(|v| *v = v.clamp(0.0, 1.0));
            c.sort_by(|a, b| a[0].total_cmp(&b[0]));
            c.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-3);
            c.truncate(16);
        }
        self
    }

    /// Curvas combinadas (canal depois da mestre), 1024 amostras RGBA; `None` se neutras.
    pub fn bake_curves(&self) -> Option<Vec<f32>> {
        let neutral = |c: &Vec<[f32; 2]>| c.len() < 2 || c.iter().all(|p| (p[0] - p[1]).abs() < 1e-4) && c[0][0] <= 0.0 && c[c.len() - 1][0] >= 1.0;
        if self.curves.iter().all(neutral) {
            return None;
        }
        let eval: Vec<Spline> = self.curves.iter().map(|c| Spline::new(if neutral(c) { &[[0.0, 0.0], [1.0, 1.0]] } else { c })).collect();
        let mut out = Vec::with_capacity(1024 * 4);
        for i in 0..1024 {
            let m = eval[0].at(i as f32 / 1023.0);
            out.extend_from_slice(&[eval[1].at(m), eval[2].at(m), eval[3].at(m), 1.0]);
        }
        Some(out)
    }
}

/// Cúbica monotônica (Fritsch–Carlson): passa pelos pontos sem ondular entre eles.
struct Spline {
    p: Vec<[f32; 2]>,
    m: Vec<f32>,
}

impl Spline {
    fn new(points: &[[f32; 2]]) -> Self {
        let p = points.to_vec();
        let n = p.len();
        let d: Vec<f32> = p.windows(2).map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]).max(1e-6)).collect();
        let mut m = vec![0.0; n];
        m[0] = d[0];
        m[n - 1] = d[n - 2];
        for i in 1..n - 1 {
            m[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { 2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i]) };
        }
        for i in 0..n - 1 {
            if d[i] == 0.0 {
                m[i] = 0.0;
                m[i + 1] = 0.0;
            } else {
                let (a, b) = (m[i] / d[i], m[i + 1] / d[i]);
                let s = a * a + b * b;
                if s > 9.0 {
                    let t = 3.0 / s.sqrt();
                    m[i] = t * a * d[i];
                    m[i + 1] = t * b * d[i];
                }
            }
        }
        Self { p, m }
    }

    fn at(&self, x: f32) -> f32 {
        let p = &self.p;
        if x <= p[0][0] {
            return p[0][1];
        }
        if x >= p[p.len() - 1][0] {
            return p[p.len() - 1][1];
        }
        let i = p.windows(2).position(|w| x < w[1][0]).unwrap_or(p.len() - 2);
        let h = p[i + 1][0] - p[i][0];
        let t = (x - p[i][0]) / h;
        let (t2, t3) = (t * t, t * t * t);
        ((2.0 * t3 - 3.0 * t2 + 1.0) * p[i][1] + (t3 - 2.0 * t2 + t) * h * self.m[i]
            + (3.0 * t2 - 2.0 * t3) * p[i + 1][1] + (t3 - t2) * h * self.m[i + 1])
            .clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Framing {
    /// "source", "16:9", "9:16", "4:3" ou "1:1".
    pub aspect: String,
    /// Voltas de 90° no sentido horário, somadas à orientação informada pelo celular.
    pub quarter_turns: u8,
    pub angle: f32, // graus, -45..45
    pub mirror_h: bool,
    pub mirror_v: bool,
    pub zoom: f32, // 1..8
    pub pan_x: f32, // -1..1
    pub pan_y: f32,
    pub squeeze: f32, // fator anamórfico, 1..2
    /// Altura máxima (menor lado) da saída; 0 = igual à captura.
    pub max_size: u32,
}

impl Default for Framing {
    fn default() -> Self {
        Self { aspect: "source".into(), quarter_turns: 0, angle: 0.0, mirror_h: false, mirror_v: false, zoom: 1.0, pan_x: 0.0, pan_y: 0.0, squeeze: 1.0, max_size: 0 }
    }
}

/// Transformação de coordenadas da saída para a textura de origem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub row0: [f32; 3],
    pub row1: [f32; 3],
}

impl Geometry {
    /// Ponto da saída (0 a 1) -> ponto da imagem de origem (0 a 1).
    pub fn source(&self, x: f32, y: f32) -> [f32; 2] {
        [self.row0, self.row1].map(|r| (r[0] * (x - 0.5) + r[1] * (y - 0.5) + r[2]).clamp(0.0, 1.0))
    }
}

impl Framing {
    pub fn sanitized(mut self) -> Self {
        clamp(&mut self.angle, -45.0, 45.0, 0.0);
        clamp(&mut self.zoom, 1.0, 8.0, 1.0);
        clamp(&mut self.pan_x, -1.0, 1.0, 0.0);
        clamp(&mut self.pan_y, -1.0, 1.0, 0.0);
        clamp(&mut self.squeeze, 1.0, 2.0, 1.0);
        self.quarter_turns %= 4;
        self
    }

    pub fn geometry(&self, w: u32, h: u32, phone_rotation: u16) -> Geometry {
        let turns = (phone_rotation / 90 + self.quarter_turns as u16) % 4;
        let (uw, uh) = if turns % 2 == 1 { (h as f32, w as f32) } else { (w as f32, h as f32) };
        let uw = uw * self.squeeze;
        let aspect = match self.aspect.as_str() {
            "16:9" => 16.0 / 9.0,
            "9:16" => 9.0 / 16.0,
            "4:3" => 4.0 / 3.0,
            "1:1" => 1.0,
            _ => uw / uh,
        };
        let (cw, ch) = if uw / uh > aspect { (uh * aspect, uh) } else { (uw, uw / aspect) };

        // Tamanho da saída: 1:1 com a captura, limitado ao que a webcam aceita.
        let mut scale = 1f32;
        if self.max_size > 0 {
            scale = scale.min(self.max_size as f32 / cw.min(ch));
        }
        scale = scale.min(3840.0 / cw.max(ch)).min((3840.0 * 2160.0 / (cw * ch)).sqrt());
        let even = |v: f32| ((v * scale / 2.0).round() as u32 * 2).max(2);
        let (width, height) = (even(cw), even(ch));

        // Aproxima o suficiente para a rotação fina não mostrar cantos vazios.
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let cover = (cos + sin.abs() * ch / cw).max(cos + sin.abs() * cw / ch);
        let (vw, vh) = (cw / (self.zoom * cover), ch / (self.zoom * cover));
        let (mx, my) = (if self.mirror_h { -1.0 } else { 1.0 }, if self.mirror_v { -1.0 } else { 1.0 });
        // A folga considera a área girada, para o reposicionamento nunca sair do quadro.
        let slack_x = ((uw - (vw * cos + vh * sin.abs())) / 2.0).max(0.0);
        let slack_y = ((uh - (vh * cos + vw * sin.abs())) / 2.0).max(0.0);
        let (px, py) = (self.pan_x * slack_x / uw, self.pan_y * slack_y / uh);

        // Saída centrada -> imagem em pé centrada.
        let up = [[cos * vw * mx / uw, sin * vh * my / uw], [-sin * vw * mx / uh, cos * vh * my / uh]];
        // Imagem em pé -> sensor (inverso da rotação horária).
        let q: [[f32; 2]; 2] = match turns {
            1 => [[0.0, 1.0], [-1.0, 0.0]],
            2 => [[-1.0, 0.0], [0.0, -1.0]],
            3 => [[0.0, -1.0], [1.0, 0.0]],
            _ => [[1.0, 0.0], [0.0, 1.0]],
        };
        let row = |r: usize| {
            [
                q[r][0] * up[0][0] + q[r][1] * up[1][0],
                q[r][0] * up[0][1] + q[r][1] * up[1][1],
                q[r][0] * px + q[r][1] * py + 0.5,
            ]
        };
        Geometry { width, height, row0: row(0), row1: row(1) }
    }
}

/// LUT 3D carregada de um arquivo .cube, RGBA f32 com vermelho variando primeiro.
#[derive(Clone, Debug)]
pub struct Lut {
    pub title: String,
    pub size: u32,
    pub data: Vec<f32>,
}

impl Lut {
    pub fn parse(text: &str) -> Result<Self, String> {
        let (mut title, mut n3, mut n1) = (String::new(), 0usize, 0usize);
        let (mut lo, mut hi) = ([0f32; 3], [1f32; 3]);
        let mut rows: Vec<[f32; 3]> = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let head = parts.next().unwrap_or_default();
            let numbers = |p: std::str::SplitWhitespace| -> Result<Vec<f32>, String> {
                p.map(|v| v.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or(format!("Linha {}: número inválido", i + 1))).collect()
            };
            match head {
                "TITLE" => title = line[5..].trim().trim_matches('"').to_string(),
                "LUT_3D_SIZE" => n3 = parts.next().and_then(|v| v.parse().ok()).ok_or("LUT_3D_SIZE inválido")?,
                "LUT_1D_SIZE" => n1 = parts.next().and_then(|v| v.parse().ok()).ok_or("LUT_1D_SIZE inválido")?,
                "DOMAIN_MIN" | "DOMAIN_MAX" => {
                    let v: [f32; 3] = numbers(parts)?.try_into().map_err(|_| format!("{head} precisa de 3 valores"))?;
                    if head == "DOMAIN_MIN" { lo = v } else { hi = v }
                }
                "LUT_3D_INPUT_RANGE" | "LUT_1D_INPUT_RANGE" => {
                    let v = numbers(parts)?;
                    if v.len() != 2 {
                        return Err(format!("{head} precisa de 2 valores"));
                    }
                    (lo, hi) = ([v[0]; 3], [v[1]; 3]);
                }
                _ => {
                    let v: [f32; 3] = numbers(line.split_whitespace())?.try_into().map_err(|_| format!("Linha {}: esperados 3 valores", i + 1))?;
                    rows.push(v);
                }
            }
        }
        if (0..3).any(|c| hi[c] <= lo[c]) {
            return Err("Domínio da LUT inválido".into());
        }
        let plain = lo == [0.0; 3] && hi == [1.0; 3];
        let (size, at): (usize, Box<dyn Fn([f32; 3]) -> [f32; 3]>) = match (n3, n1) {
            (2..=129, 0) => {
                if rows.len() != n3 * n3 * n3 {
                    return Err(format!("LUT incompleta: {} de {} valores", rows.len(), n3 * n3 * n3));
                }
                if plain {
                    let data = rows.iter().flat_map(|v| [v[0], v[1], v[2], 1.0]).collect();
                    return Ok(Self { title, size: n3 as u32, data });
                }
                (n3.max(33), Box::new(move |c| trilinear(&rows, n3, c)))
            }
            (0, 2..=65536) => {
                if rows.len() != n1 {
                    return Err(format!("LUT incompleta: {} de {n1} valores", rows.len()));
                }
                (65, Box::new(move |c| std::array::from_fn(|k| {
                    let x = c[k].clamp(0.0, 1.0) * (n1 - 1) as f32;
                    let i = (x as usize).min(n1 - 2);
                    rows[i][k] + (rows[i + 1][k] - rows[i][k]) * (x - i as f32)
                })))
            }
            _ => return Err("Arquivo .cube sem LUT_3D_SIZE (2 a 129) ou LUT_1D_SIZE".into()),
        };
        // Domínio próprio ou 1D: reamostra para uma grade 0..1.
        let mut data = Vec::with_capacity(size * size * size * 4);
        for i in 0..size * size * size {
            let idx = [i % size, i / size % size, i / size / size];
            let c = std::array::from_fn(|k| (idx[k] as f32 / (size - 1) as f32 - lo[k]) / (hi[k] - lo[k]));
            let v = at(c);
            data.extend_from_slice(&[v[0], v[1], v[2], 1.0]);
        }
        Ok(Self { title, size: size as u32, data })
    }
}

fn trilinear(rows: &[[f32; 3]], n: usize, c: [f32; 3]) -> [f32; 3] {
    let p: [f32; 3] = std::array::from_fn(|k| c[k].clamp(0.0, 1.0) * (n - 1) as f32);
    let b: [usize; 3] = std::array::from_fn(|k| (p[k] as usize).min(n - 2));
    let mut out = [0f32; 3];
    for corner in 0..8usize {
        let o = [corner & 1, corner >> 1 & 1, corner >> 2];
        let w: f32 = (0..3).map(|k| { let f = p[k] - b[k] as f32; if o[k] == 1 { f } else { 1.0 - f } }).product();
        let v = rows[(b[2] + o[2]) * n * n + (b[1] + o[1]) * n + b[0] + o[0]];
        (0..3).for_each(|k| out[k] += v[k] * w);
    }
    out
}

/// IEEE 754 binary16, para texturas RGBA16F.
pub fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let (sign, exp, man) = ((b >> 16 & 0x8000) as u16, (b >> 23 & 0xff) as i32 - 112, b & 0x7f_ffff);
    match exp {
        e if e >= 31 => sign | 0x7bff,
        e if e <= -11 => sign,
        e if e <= 0 => {
            let m = man | 0x80_0000;
            sign | ((m >> (14 - e)) + (m >> (13 - e) & 1)) as u16
        }
        e => sign | (((e as u32) << 10 | man >> 13) + (man >> 12 & 1)).min(0x7bff) as u16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(g: &Geometry, x: f32, y: f32) -> (f32, f32) {
        let (px, py) = (x - 0.5, y - 0.5);
        (g.row0[0] * px + g.row0[1] * py + g.row0[2], g.row1[0] * px + g.row1[1] * py + g.row1[2])
    }
    fn near(a: (f32, f32), b: (f32, f32)) {
        assert!((a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4, "{a:?} != {b:?}");
    }

    #[test]
    fn focus_point_maps_back_to_the_sensor() {
        let near = |a: [f32; 2], b: [f32; 2]| assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4, "{a:?} {b:?}");
        near(Framing::default().geometry(1920, 1080, 0).source(0.2, 0.3), [0.2, 0.3]);
        // Girado 90° no sentido horário, o topo esquerdo da saída é o canto inferior esquerdo do sensor.
        near(Framing::default().geometry(1920, 1080, 90).source(0.0, 0.0), [0.0, 1.0]);
        near(Framing { mirror_h: true, ..Default::default() }.geometry(1920, 1080, 0).source(0.2, 0.3), [0.8, 0.3]);
        near(Framing { zoom: 2.0, ..Default::default() }.geometry(1920, 1080, 0).source(0.0, 0.0), [0.25, 0.25]);
    }

    #[test]
    fn identity_and_rotation() {
        let g = Framing::default().geometry(1920, 1080, 0);
        assert_eq!((g.width, g.height), (1920, 1080));
        near(map(&g, 0.2, 0.7), (0.2, 0.7));
        // 90° horário: o canto superior esquerdo da saída é o inferior esquerdo da origem.
        let g = Framing::default().geometry(1920, 1080, 90);
        assert_eq!((g.width, g.height), (1080, 1920));
        near(map(&g, 0.0, 0.0), (0.0, 1.0));
        near(map(&g, 1.0, 0.0), (0.0, 0.0));
        let g = Framing::default().geometry(1920, 1080, 270);
        near(map(&g, 0.0, 0.0), (1.0, 0.0));
    }

    #[test]
    fn crops_never_leave_the_frame() {
        for aspect in ["source", "16:9", "9:16", "4:3", "1:1"] {
            for angle in [-45.0, -10.0, 0.0, 7.0, 45.0] {
                for (px, py) in [(1.0, 1.0), (-1.0, 0.3)] {
                    for rot in [0, 90, 180, 270] {
                        let f = Framing { aspect: aspect.into(), angle, zoom: 1.7, pan_x: px, pan_y: py, mirror_h: true, ..Default::default() };
                        let g = f.geometry(3840, 2160, rot);
                        assert!(g.width % 2 == 0 && g.height % 2 == 0);
                        for c in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                            let (u, v) = map(&g, c.0, c.1);
                            assert!((-1e-3..=1.001).contains(&u) && (-1e-3..=1.001).contains(&v), "{aspect} {angle} {rot}: {u} {v}");
                        }
                    }
                }
            }
        }
        let g = Framing { aspect: "9:16".into(), ..Default::default() }.geometry(1920, 1080, 0);
        assert_eq!((g.width, g.height), (608, 1080));
        let g = Framing { max_size: 1080, ..Default::default() }.geometry(3840, 2160, 0);
        assert_eq!((g.width, g.height), (1920, 1080));
        let g = Framing { squeeze: 1.33, ..Default::default() }.geometry(3840, 2160, 0);
        assert!(g.width <= 3840 && (g.width as f32 / g.height as f32 - 16.0 / 9.0 * 1.33).abs() < 0.01);
    }

    #[test]
    fn curves() {
        assert!(Grade::default().bake_curves().is_none());
        let mut g = Grade::default();
        g.curves[0] = vec![[0.0, 0.0], [0.25, 0.15], [0.75, 0.85], [1.0, 1.0]];
        let c = g.bake_curves().unwrap();
        let r: Vec<f32> = c.chunks(4).map(|p| p[0]).collect();
        assert!(r.windows(2).all(|w| w[1] >= w[0]));
        assert!((r[256] - 0.15).abs() < 0.01 && r[0] == 0.0 && r[1023] == 1.0);
    }

    #[test]
    fn cube_files() {
        let mut t = String::from("TITLE \"Inverte\"\nLUT_3D_SIZE 2\n# c\n");
        for i in 0..8 {
            t += &format!("{} {} {}\n", 1 - (i & 1), 1 - (i >> 1 & 1), 1 - (i >> 2));
        }
        let l = Lut::parse(&t).unwrap();
        assert_eq!((l.title.as_str(), l.size, l.data.len()), ("Inverte", 2, 32));
        assert_eq!(&l.data[..4], &[1.0, 1.0, 1.0, 1.0]);
        assert!(Lut::parse("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        assert!(Lut::parse("LUT_3D_SIZE 2\n0 0 nan\n").is_err());
        assert!(Lut::parse("oi").is_err());
        let one = Lut::parse("LUT_1D_SIZE 2\n0 0 0\n1 0.5 1\n").unwrap();
        assert_eq!(one.size, 65);
        let last = &one.data[one.data.len() - 4..];
        assert!((last[0] - 1.0).abs() < 1e-5 && (last[1] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn halves() {
        for (f, h) in [(0.0, 0), (1.0, 0x3c00), (0.5, 0x3800), (-2.0, 0xc000), (65504.0, 0x7bff), (1e9, 0x7bff), (6.1035156e-5, 0x0400)] {
            assert_eq!(half(f), h, "{f}");
        }
        assert_eq!(half(3.0517578e-5), 0x0200);
    }

    #[test]
    fn hostile_presets_are_clamped() {
        let g: Grade = serde_json::from_str(r#"{"exposure":99,"gamma":-3,"saturation":7,"futuro":1}"#).unwrap();
        let g = g.sanitized();
        assert_eq!((g.exposure, g.gamma, g.saturation), (4.0, 0.4, 2.0));
    }
}
