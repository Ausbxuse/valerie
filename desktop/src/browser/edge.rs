//! What shows while CEF paints a resized page (0.1-1 s), as iter-864's: the last frame scaled
//! evenly to fit the new box, at its top left as a page sits, and the rest of the box the page's
//! own background, sampled from the frame's right and bottom edges.

use gpui::RenderImage;

/// The frame's scale in a `bw`×`bh` box (device px): None when it fits (CEF's rounding, ≤ 2 px a
/// side), else the even scale that fits it whole, whichever side is tighter.
pub fn uniform_k(fw: u32, fh: u32, bw: u32, bh: u32) -> Option<f32> {
    let exact = (fw as i32 - bw as i32).abs() <= 2 && (fh as i32 - bh as i32).abs() <= 2;
    if fw == 0 || fh == 0 || bw == 0 || bh == 0 || exact {
        return None;
    }
    Some((bw as f32 / fw as f32).min(bh as f32 / fh as f32))
}

/// The commonest colour (r, g, b) on a frame's right column and bottom row: the page's
/// background where it shows past the scaled frame. `px` is BGRA rows of `stride`.
pub fn edge_rgb(px: &[u8], stride: usize, w: usize, h: usize) -> Option<[u8; 3]> {
    if w == 0 || h == 0 || px.len() < stride * (h - 1) + w * 4 {
        return None;
    }
    const N: usize = 48;
    let at = |x: usize, y: usize| {
        let i = y * stride + x * 4;
        [px[i + 2], px[i + 1], px[i]]
    };
    let mut seen: Vec<([u8; 3], u32)> = Vec::new();
    let mut add = |c: [u8; 3]| match seen.iter_mut().find(|(s, _)| *s == c) {
        Some((_, n)) => *n += 1,
        None => seen.push((c, 1)),
    };
    for i in 0..N {
        add(at(w - 1, (i * (h - 1)) / (N - 1)));
        add(at((i * (w - 1)) / (N - 1), h - 1));
    }
    seen.into_iter().max_by_key(|&(_, n)| n).map(|(c, _)| c)
}

/// A stale frame's look in a `bw`×`bh` box: its scale and the page's background colour.
pub fn stale(im: &RenderImage, bw: u32, bh: u32) -> Option<(f32, gpui::Rgba)> {
    let s = im.size(0);
    let (w, h) = (s.width.0 as u32, s.height.0 as u32);
    let k = uniform_k(w, h, bw, bh)?;
    let c = im
        .as_bytes(0)
        .and_then(|px| edge_rgb(px, w as usize * 4, w as usize, h as usize));
    let [r, g, b] = c.unwrap_or([255, 255, 255]);
    let f = |v: u8| v as f32 / 255.0;
    Some((
        k,
        gpui::Rgba {
            r: f(r),
            g: f(g),
            b: f(b),
            a: 1.0,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::{edge_rgb, uniform_k};

    /// iter-864's numbers: the 1846 px frame in the 3712 px box keeps its size (height is the
    /// tighter side), the 3712 px one back in 1846 halves; CEF's rounding is no resize.
    #[test]
    fn a_stale_frame_scales_evenly_by_the_tighter_side() {
        assert_eq!(uniform_k(1846, 1965, 1846, 1964), None);
        let k = uniform_k(1846, 1965, 3712, 1964).unwrap();
        assert!((k - 1964.0 / 1965.0).abs() < 1e-6, "{k}");
        let k = uniform_k(3712, 1965, 1846, 1964).unwrap();
        assert!((k - 1846.0 / 3712.0).abs() < 1e-6, "{k}");
    }

    /// A page's background on its edges wins over a line drawn across them.
    #[test]
    fn the_edge_colour_is_the_commonest_one() {
        let (w, h) = (100, 80);
        let mut px = vec![0u8; w * h * 4];
        for (i, p) in px.chunks_mut(4).enumerate() {
            let c = match i % w == 50 {
                true => [255, 255, 255, 255],
                false => [0x77, 0xaa, 0x22, 255],
            };
            p.copy_from_slice(&c);
        }
        assert_eq!(edge_rgb(&px, w * 4, w, h), Some([0x22, 0xaa, 0x77]));
        assert_eq!(edge_rgb(&px[..10], w * 4, w, h), None);
    }
}
