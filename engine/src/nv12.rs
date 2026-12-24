//! Padrão de teste em NV12.

/// Colour bars, a sweeping band and an orientation marker, in NV12.
pub fn test_pattern(buf: &mut Vec<u8>, w: usize, h: usize, phase: f32) {
    // BT.709 limited-range YUV for white, yellow, cyan, green, magenta, red, blue, black.
    const BARS: [(u8, u8, u8); 8] = [
        (235, 128, 128), (219, 16, 138), (188, 154, 16), (173, 42, 26),
        (78, 214, 230), (63, 102, 240), (32, 240, 118), (16, 128, 128),
    ];
    buf.resize(w * h * 3 / 2, 0);
    let sweep = ((phase * w as f32) as usize) % w;
    let band = ((phase * 0.37).fract() * h as f32) as usize;
    let (yp, uvp) = buf.split_at_mut(w * h);
    for y in 0..h {
        for x in 0..w {
            let (mut yy, _, _) = BARS[(x * 8 / w).min(7)];
            if x.abs_diff(sweep) < 40 || (y >= band && y < band + 24) {
                yy = 235;
            }
            if x < 96 && y < 96 && x >= 32 && y >= 32 {
                yy = 128; // grey square: must sit in the top-left corner
            }
            yp[y * w + x] = yy;
        }
    }
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            let (_, u, v) = BARS[(x * 2 * 8 / w).min(7)];
            let o = y * w + x * 2;
            uvp[o] = u;
            uvp[o + 1] = v;
        }
    }
}

