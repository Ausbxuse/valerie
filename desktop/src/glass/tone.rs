//! The frost recipe (nix-config's ghostty/frost-background.py, as iter-864 baked it): blur,
//! saturate, dim, lift, mix toward the theme's backdrop, then a dithered BGRA picture.

use image::RgbaImage;

/// The wallpaper is cover-cropped to this 16:9 reference frame (the blur is given at it).
pub const REF_W: u32 = 2560;
pub const REF_H: u32 = 1440;
/// The blur and tone run at this work size; the picture is drawn upscaled from `OUT_*`.
pub const WORK_W: u32 = 512;
pub const WORK_H: u32 = 288;
pub const OUT_W: u32 = 1280;
pub const OUT_H: u32 = 720;

pub type Px = [f32; 3];

/// One theme's recipe (frost-background.py's flags), in per mille so it hashes.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Recipe {
    pub tint_pm: u32,
    pub dim_pm: u32,
    pub lift_pm: u32,
    pub saturate_pm: u32,
    /// Gaussian sigma at the 2560-wide reference size.
    pub blur_px: u32,
}

impl Recipe {
    pub fn for_theme(dark: bool) -> Recipe {
        if dark {
            // Ghostty's dark background: --tint 0.62 --dim 0.5
            Recipe {
                tint_pm: 620,
                dim_pm: 500,
                lift_pm: 1000,
                saturate_pm: 1200,
                blur_px: 34,
            }
        } else {
            // light: brighter, more milk (lift pulls toward white before the mix)
            Recipe {
                tint_pm: 700,
                dim_pm: 1000,
                lift_pm: 700,
                saturate_pm: 1200,
                blur_px: 34,
            }
        }
    }
}

/// The work-size wallpaper frosted with `r`, mixed toward `bg` (sRGB 0..255).
pub fn frost(mut art: Vec<Px>, bg: Px, r: &Recipe) -> Vec<Px> {
    let sigma = r.blur_px as f32 * WORK_W as f32 / REF_W as f32;
    blur(&mut art, WORK_W as usize, WORK_H as usize, sigma);
    let pm = |v: u32| v as f32 / 1e3;
    let (tint, dim, lift, sat) = (
        pm(r.tint_pm),
        pm(r.dim_pm),
        pm(r.lift_pm),
        pm(r.saturate_pm),
    );
    for p in art.iter_mut() {
        // PIL ImageEnhance.Color: blend with the ITU-R 601 grey
        let g = 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
        for c in 0..3 {
            let v = (g + (p[c] - g) * sat).clamp(0.0, 255.0) * dim;
            let v = 255.0 - (255.0 - v) * lift;
            p[c] = bg[c] * tint + v * (1.0 - tint);
        }
    }
    art
}

/// Gaussian blur as three box passes per axis (Kovesi's box sizes), sigma in pixels.
pub fn blur(px: &mut [Px], w: usize, h: usize, sigma: f32) {
    let n = 3.0;
    let wl = (12.0 * sigma * sigma / n + 1.0).sqrt().floor() as i32;
    let wl = if wl % 2 == 0 { wl - 1 } else { wl };
    let wu = wl + 2;
    let m = ((12.0 * sigma * sigma - n * (wl * wl) as f32 - 4.0 * n * wl as f32 - 3.0 * n)
        / (-4.0 * wl as f32 - 4.0))
        .round() as i32;
    let mut tmp = vec![[0.0f32; 3]; px.len()];
    for i in 0..3 {
        let r = ((if i < m { wl } else { wu } - 1) / 2).max(0) as usize;
        box_pass(px, &mut tmp, w, h, r, true);
        box_pass(&tmp, px, w, h, r, false);
    }
}

fn box_pass(src: &[Px], dst: &mut [Px], w: usize, h: usize, r: usize, horiz: bool) {
    let (len, lines) = if horiz { (w, h) } else { (h, w) };
    let idx = |line: usize, i: usize| if horiz { line * w + i } else { i * w + line };
    let norm = 1.0 / (2 * r + 1) as f32;
    let r = r as isize;
    for line in 0..lines {
        let at = |i: isize| src[idx(line, i.clamp(0, len as isize - 1) as usize)];
        let mut acc = [0.0f32; 3];
        for k in -r..=r {
            let p = at(k);
            (0..3).for_each(|c| acc[c] += p[c]);
        }
        for i in 0..len {
            dst[idx(line, i)] = acc.map(|v| v * norm);
            let (add, sub) = (at(i as isize + r + 1), at(i as isize - r));
            (0..3).for_each(|c| acc[c] += add[c] - sub[c]);
        }
    }
}

/// The work layer upscaled (bilinear) to OUT size with a seeded +-0.5 LSB dither, as BGRA:
/// the same input always gives the same pixels, and no banding in the smooth gradients.
pub fn picture(work: &[Px]) -> RgbaImage {
    let (ww, wh) = (WORK_W as usize, WORK_H as usize);
    let (sx, sy) = (ww as f32 / OUT_W as f32, wh as f32 / OUT_H as f32);
    let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut rnd = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    };
    let mut out = RgbaImage::new(OUT_W, OUT_H);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (ww - 1) as f32);
        let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (wh - 1) as f32);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(ww - 1), (y0 + 1).min(wh - 1));
        let (tx, ty) = (fx.fract(), fy.fract());
        let lerp =
            |a: Px, b: Px, t: f32| -> Px { std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t) };
        let top = lerp(work[y0 * ww + x0], work[y0 * ww + x1], tx);
        let bottom = lerp(work[y1 * ww + x0], work[y1 * ww + x1], tx);
        let v = lerp(top, bottom, ty);
        let d = rnd();
        let q = |c: f32| (c + d).round().clamp(0.0, 255.0) as u8;
        p.0 = [q(v[2]), q(v[1]), q(v[0]), 255];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(c: Px) -> Vec<Px> {
        vec![c; (WORK_W * WORK_H) as usize]
    }

    #[test]
    fn blur_keeps_a_flat_image_and_spreads_a_dot() {
        let mut px = flat([10.0, 20.0, 30.0]);
        blur(&mut px, WORK_W as usize, WORK_H as usize, 6.8);
        assert!(
            px.iter()
                .all(|p| (p[0] - 10.0).abs() < 1e-3 && (p[2] - 30.0).abs() < 1e-3)
        );
        let (w, h) = (64, 64);
        let mut dot = vec![[0.0f32; 3]; w * h];
        dot[32 * w + 32] = [255.0; 3];
        blur(&mut dot, w, h, 3.0);
        assert!(dot[32 * w + 32][0] < 20.0 && dot[32 * w + 35][0] > 0.5);
    }

    #[test]
    fn frost_mixes_toward_the_backdrop() {
        let bg = [15.0, 14.0, 18.0];
        // (theme dark?, wallpaper, expected channel 0 within 1)
        let cases = [
            (true, [255.0, 255.0, 255.0], 15.0 * 0.62 + 127.5 * 0.38),
            (true, [0.0, 0.0, 0.0], 15.0 * 0.62),
            (false, [0.0, 0.0, 0.0], 15.0 * 0.7 + 255.0 * 0.3 * 0.3),
        ];
        for (dark, wall, want) in cases {
            let out = frost(flat(wall), bg, &Recipe::for_theme(dark));
            assert!(
                (out[1000][0] - want).abs() < 1.0,
                "{dark} {wall:?}: {}",
                out[1000][0]
            );
        }
    }

    #[test]
    fn picture_is_bgra_at_out_size_and_deterministic() {
        let a = picture(&flat([200.0, 100.0, 50.0]));
        assert_eq!(a.dimensions(), (OUT_W, OUT_H));
        let p = a.get_pixel(10, 10).0;
        assert!(p[0].abs_diff(50) <= 1 && p[2].abs_diff(200) <= 1 && p[3] == 255);
        assert_eq!(a, picture(&flat([200.0, 100.0, 50.0])));
    }
}
