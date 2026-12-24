//! LUTs criativas que acompanham o programa. São receitas próprias, calculadas aqui:
//! nenhuma tabela de fabricante é copiada. Os nomes só indicam a referência visual.

use crate::grade::Lut;

struct Look {
    group: &'static str,
    name: &'static str,
    contrast: f32,
    /// Preto e branco de saída.
    black: f32,
    white: f32,
    shadows: [f32; 3],
    highlights: [f32; 3],
    saturation: f32,
    /// Quanto as altas luzes perdem cor.
    rolloff: f32,
    /// [matiz em graus, largura, desvio em graus, saturação, luminância]
    hues: &'static [[f32; 5]],
    /// Pesos do preto e branco; vazio mantém a cor.
    mono: Option<[f32; 3]>,
}

const N: Look = Look { group: "", name: "", contrast: 0.0, black: 0.0, white: 1.0, shadows: [0.0; 3], highlights: [0.0; 3], saturation: 1.0, rolloff: 0.0, hues: &[], mono: None };
const CAMERAS: &str = "Estilo de câmera";
const FILM: &str = "Película";
const MOOD: &str = "Cinema";

const LOOKS: &[Look] = &[
    Look { group: CAMERAS, name: "Estilo Alexa", contrast: 0.16, black: 0.008, white: 0.985, highlights: [0.012, 0.004, -0.014], saturation: 0.92, rolloff: 0.45, hues: &[[115.0, 45.0, 6.0, -0.22, 0.0], [215.0, 40.0, -6.0, -0.1, -0.02]], ..N },
    Look { group: CAMERAS, name: "Estilo Venice", contrast: 0.12, black: 0.004, shadows: [-0.006, 0.0, 0.01], highlights: [0.014, 0.004, -0.008], saturation: 0.98, rolloff: 0.35, hues: &[[25.0, 28.0, 3.0, 0.05, 0.02], [120.0, 40.0, 8.0, -0.15, 0.0]], ..N },
    Look { group: CAMERAS, name: "Estilo RED", contrast: 0.32, shadows: [-0.012, 0.002, 0.014], highlights: [0.008, 0.002, -0.006], saturation: 1.08, rolloff: 0.25, hues: &[[205.0, 40.0, -8.0, 0.1, -0.03], [110.0, 40.0, 0.0, -0.15, -0.02]], ..N },
    Look { group: CAMERAS, name: "Estilo Blackmagic", contrast: 0.22, black: 0.006, shadows: [-0.004, 0.004, 0.006], highlights: [0.016, 0.006, -0.012], saturation: 1.04, rolloff: 0.3, hues: &[[20.0, 25.0, 4.0, 0.08, 0.0]], ..N },
    Look { group: CAMERAS, name: "Estilo Canon", contrast: 0.1, highlights: [0.018, 0.006, -0.01], saturation: 1.08, rolloff: 0.2, hues: &[[20.0, 30.0, 2.0, 0.06, 0.04], [350.0, 25.0, 4.0, 0.08, 0.0], [120.0, 40.0, -5.0, -0.08, 0.0]], ..N },
    Look { group: CAMERAS, name: "Estilo Sony", contrast: 0.14, shadows: [-0.006, 0.0, 0.008], highlights: [-0.004, 0.004, 0.004], saturation: 1.05, rolloff: 0.15, hues: &[[210.0, 40.0, -4.0, 0.1, 0.0], [60.0, 25.0, 4.0, -0.08, 0.0]], ..N },
    Look { group: CAMERAS, name: "Estilo Fujifilm", contrast: -0.06, black: 0.022, white: 0.965, shadows: [-0.006, 0.006, 0.006], highlights: [0.006, 0.004, -0.006], saturation: 0.78, rolloff: 0.4, hues: &[[120.0, 45.0, 12.0, -0.1, -0.02], [210.0, 40.0, -10.0, -0.05, 0.0]], ..N },
    Look { group: FILM, name: "Cópia de cinema", contrast: 0.38, black: 0.012, white: 0.965, shadows: [-0.02, 0.006, 0.018], highlights: [0.03, 0.012, -0.03], saturation: 1.02, rolloff: 0.4, hues: &[[120.0, 45.0, 10.0, -0.2, -0.03], [210.0, 40.0, -14.0, -0.05, -0.03]], ..N },
    Look { group: FILM, name: "Retrato quente", contrast: 0.02, black: 0.025, white: 0.985, shadows: [0.004, 0.004, 0.0], highlights: [0.028, 0.012, -0.018], saturation: 0.92, rolloff: 0.3, hues: &[[25.0, 28.0, 3.0, 0.05, 0.05], [120.0, 45.0, -10.0, -0.2, 0.02]], ..N },
    Look { group: FILM, name: "Retrato suave", contrast: -0.1, black: 0.035, shadows: [-0.006, 0.01, 0.006], highlights: [0.006, 0.008, 0.0], saturation: 0.85, rolloff: 0.25, hues: &[[120.0, 45.0, 16.0, -0.15, 0.06], [25.0, 28.0, 0.0, -0.05, 0.05]], ..N },
    Look { group: FILM, name: "Slide clássico", contrast: 0.42, shadows: [0.008, -0.004, 0.0], highlights: [0.018, 0.004, -0.02], saturation: 1.2, rolloff: 0.15, hues: &[[0.0, 28.0, -3.0, 0.12, -0.04], [210.0, 40.0, 6.0, 0.08, -0.06], [55.0, 25.0, -6.0, 0.08, 0.0]], ..N },
    Look { group: FILM, name: "Noturno tungstênio", contrast: 0.18, black: 0.02, shadows: [-0.03, 0.008, 0.04], highlights: [0.03, 0.0, -0.01], saturation: 1.02, rolloff: 0.2, hues: &[[30.0, 30.0, -8.0, 0.1, 0.0], [200.0, 45.0, -10.0, 0.12, 0.0]], ..N },
    Look { group: FILM, name: "Super 8", contrast: 0.12, black: 0.055, white: 0.95, shadows: [0.02, 0.004, -0.012], highlights: [0.03, 0.018, -0.045], saturation: 0.88, rolloff: 0.3, hues: &[[210.0, 45.0, -22.0, -0.2, 0.0], [120.0, 45.0, -14.0, -0.15, 0.0]], ..N },
    Look { group: FILM, name: "Prata retida", contrast: 0.5, white: 0.98, shadows: [-0.006, 0.0, 0.008], saturation: 0.42, rolloff: 0.3, ..N },
    Look { group: FILM, name: "P&B clássico", contrast: 0.3, black: 0.01, white: 0.985, mono: Some([0.35, 0.5, 0.15]), ..N },
    Look { group: FILM, name: "P&B retrato", contrast: 0.08, black: 0.03, white: 0.98, shadows: [0.006, 0.002, -0.004], highlights: [0.008, 0.003, -0.006], mono: Some([0.55, 0.4, 0.05]), ..N },
    Look { group: MOOD, name: "Teal e laranja", contrast: 0.24, shadows: [-0.045, 0.012, 0.04], highlights: [0.04, 0.008, -0.045], saturation: 1.05, rolloff: 0.15, hues: &[[25.0, 28.0, 0.0, 0.12, 0.02], [215.0, 50.0, -22.0, 0.05, -0.02], [120.0, 45.0, 25.0, -0.35, -0.02]], ..N },
    Look { group: MOOD, name: "Hora dourada", contrast: 0.06, black: 0.012, shadows: [0.018, 0.004, -0.01], highlights: [0.05, 0.022, -0.06], saturation: 1.06, rolloff: 0.1, hues: &[[120.0, 45.0, -18.0, -0.1, 0.0]], ..N },
    Look { group: MOOD, name: "Noite azul", contrast: 0.2, white: 0.94, shadows: [-0.035, 0.0, 0.05], highlights: [-0.03, 0.0, 0.03], saturation: 0.78, rolloff: 0.2, hues: &[[25.0, 28.0, 0.0, 0.1, 0.0]], ..N },
    Look { group: MOOD, name: "Suspense verde", contrast: 0.28, black: 0.01, white: 0.96, shadows: [-0.025, 0.018, -0.004], highlights: [0.004, 0.018, -0.03], saturation: 0.72, rolloff: 0.25, ..N },
    Look { group: MOOD, name: "Pastel", contrast: -0.22, black: 0.05, white: 0.99, shadows: [0.012, 0.0, 0.016], highlights: [0.012, 0.004, 0.0], saturation: 0.8, rolloff: 0.2, hues: &[[25.0, 28.0, 0.0, 0.0, 0.05]], ..N },
    Look { group: MOOD, name: "Drama", contrast: 0.55, white: 0.97, shadows: [-0.012, 0.0, 0.014], highlights: [0.016, 0.004, -0.014], saturation: 0.82, rolloff: 0.35, hues: &[[25.0, 28.0, 0.0, 0.1, 0.0]], ..N },
];

/// `[{ "group", "items": [nome] }]`, na ordem da lista.
pub fn groups() -> serde_json::Value {
    [CAMERAS, FILM, MOOD].iter().map(|g| serde_json::json!({ "group": g, "items": LOOKS.iter().filter(|l| l.group == *g).map(|l| l.name).collect::<Vec<_>>() })).collect()
}

pub fn exists(name: &str) -> bool {
    LOOKS.iter().any(|l| l.name.eq_ignore_ascii_case(name))
}

pub fn lut(name: &str) -> Option<Lut> {
    let look = LOOKS.iter().find(|l| l.name == name)?;
    let n = 33usize;
    let data = (0..n * n * n).flat_map(|i| {
        let c = [i % n, i / n % n, i / n / n].map(|v| v as f32 / (n - 1) as f32);
        let v = look.at(c);
        [v[0], v[1], v[2], 1.0]
    }).collect();
    Some(Lut { title: name.into(), size: n as u32, data })
}

impl Look {
    fn at(&self, c: [f32; 3]) -> [f32; 3] {
        let mut c = c;
        if let Some(w) = self.mono {
            c = [c[0] * w[0] + c[1] * w[1] + c[2] * w[2]; 3];
        }
        // Matizes, com peso pela saturação para não mexer nos cinzas.
        let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let chroma = max - min;
        if chroma > 1e-5 {
            let h = 60.0 * if max == c[0] { ((c[1] - c[2]) / chroma).rem_euclid(6.0) } else if max == c[1] { (c[2] - c[0]) / chroma + 2.0 } else { (c[0] - c[1]) / chroma + 4.0 };
            let (mut turn, mut sat, mut lum) = (0.0, 0.0, 0.0);
            for q in self.hues {
                let d = (h - q[0] + 180.0).rem_euclid(360.0) - 180.0;
                let w = (-(d / q[1]).powi(2)).exp();
                (turn, sat, lum) = (turn + w * q[2], sat + w * q[3], lum + w * q[4]);
            }
            let y = luma(c);
            let (sin, cos) = turn.to_radians().sin_cos();
            // Rotação em torno do eixo dos cinzas, com a luma mantida.
            let k = (1.0 - cos) / 3.0;
            let s = sin / 3f32.sqrt();
            let r = [
                c[0] * (cos + k) + c[1] * (k - s) + c[2] * (k + s),
                c[0] * (k + s) + c[1] * (cos + k) + c[2] * (k - s),
                c[0] * (k - s) + c[1] * (k + s) + c[2] * (cos + k),
            ];
            let ry = luma(r);
            c = r.map(|v| (y + (v - ry) * (1.0 + sat)) + lum * chroma);
        }
        let k = self.contrast;
        c = c.map(|v| { let v = v.clamp(0.0, 1.0); v + k * v * (1.0 - v) * (2.0 * v - 0.9) });
        let y = luma(c).clamp(0.0, 1.0);
        let sat = self.saturation * (1.0 - self.rolloff * y.powi(4));
        // As pontas ficam neutras: preto e branco puros não ganham tinta.
        let low = (1.0 - y).powi(2) * (1.0 - (-10.0 * y).exp());
        let high = y * y * (1.0 - (-10.0 * (1.0 - y)).exp());
        std::array::from_fn(|i| {
            let v = y + (c[i] - y) * sat + self.shadows[i] * low * 1.6 + self.highlights[i] * high * 1.6;
            self.black + (self.white - self.black) * v.clamp(0.0, 1.0)
        })
    }
}

fn luma(c: [f32; 3]) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_smooth_and_keep_the_ends() {
        for l in LOOKS {
            let gray: Vec<[f32; 3]> = (0..=255).map(|i| l.at([i as f32 / 255.0; 3])).collect();
            for w in gray.windows(2) {
                assert!((0..3).all(|k| w[1][k] >= w[0][k] - 1e-4), "{}: tom inverte", l.name);
            }
            for g in [gray[0], gray[255]] {
                assert!(g.iter().all(|v| (v - g[0]).abs() < 1e-3), "{}: ponta com cor {g:?}", l.name);
            }
            // Pele não pode virar verde, magenta nem cinza (a não ser no P&B).
            let s = l.at([0.78, 0.58, 0.47]);
            assert!(l.mono.is_some() || (s[0] > s[1] && s[1] > s[2] && s[0] - s[2] > 0.08), "{}: pele {s:?}", l.name);
            let t = lut(l.name).unwrap();
            assert_eq!(t.data.len(), 33 * 33 * 33 * 4);
            assert!(t.data.iter().all(|v| (0.0..=1.0).contains(v)));
            // Vizinhos próximos: sem degraus visíveis em degradês.
            for i in 0..33 * 33 * 33 {
                if i % 33 < 32 {
                    assert!((0..3).all(|k| (t.data[i * 4 + k] - t.data[i * 4 + 4 + k]).abs() < 0.12), "{}: degrau em {i}", l.name);
                }
            }
        }
    }
}
