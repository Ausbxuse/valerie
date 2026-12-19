//! The PDF viewer's noir recolour (`Ctrl-r`, zathura's `recolor-keephue`, as iter-864's): a
//! render's lightness flipped between the theme's ground and text, hues kept, the page's raster
//! images spared; one switch for the session.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Hsla, Rgba};
use image::RgbaImage;

static ON: AtomicBool = AtomicBool::new(false);

/// Whether PDFs show recoloured.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// `Ctrl-r`: every PDF, and the ones opened later.
pub fn toggle() {
    ON.fetch_xor(true, Ordering::Relaxed);
}

/// A theme colour as the render's `[b, g, r]` bytes (pdfium renders BGRA).
pub fn bgr(c: Hsla) -> [u8; 3] {
    let c = Rgba::from(c);
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [b(c.b), b(c.g), b(c.r)]
}

/// Image boxes (fractions of the unturned page) as pixel rects of a `w` x `h` render, a pixel of
/// slack around each.
pub fn keep_rects(boxes: &[[f32; 4]], w: u32, h: u32) -> Vec<[u32; 4]> {
    let (fw, fh) = (w as f32, h as f32);
    let rect = |b: &[f32; 4]| {
        let x0 = (b[0] * fw - 1.0).floor().max(0.0) as u32;
        let y0 = (b[1] * fh - 1.0).floor().max(0.0) as u32;
        let x1 = ((b[2] * fw + 1.0).ceil() as u32).min(w);
        let y1 = ((b[3] * fh + 1.0).ceil() as u32).min(h);
        [x0, y0, x1, y1]
    };
    boxes.iter().map(rect).collect()
}

/// White becomes `bg`, black `fg` (both `[b, g, r]`), greys follow the theme's tint and colours
/// keep their hue; pixels inside `keep` stay as they are.
pub fn recolor(img: &mut RgbaImage, bg: [u8; 3], fg: [u8; 3], keep: &[[u32; 4]]) {
    let lum = |c: [u8; 3]| 0.114 * c[0] as f32 + 0.587 * c[1] as f32 + 0.299 * c[2] as f32;
    let (lb, lf) = (lum(bg), lum(fg));
    for (x, y, p) in img.enumerate_pixels_mut() {
        if keep
            .iter()
            .any(|k| x >= k[0] && x < k[2] && y >= k[1] && y < k[3])
        {
            continue;
        }
        let c = [p.0[0], p.0[1], p.0[2]];
        let l = lum(c);
        let t = l / 255.0;
        let d = lf + (lb - lf) * t - l;
        let (hi, lo) = (c.iter().max().copied(), c.iter().min().copied());
        let sat = f32::from(hi.unwrap_or(0) - lo.unwrap_or(0)) / 255.0;
        for k in 0..3 {
            let base = bg[k] as f32 * t + fg[k] as f32 * (1.0 - t);
            let keep = c[k] as f32 + d;
            p.0[k] = (base * (1.0 - sat) + keep * sat).clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flips_lightness() {
        let mut im = RgbaImage::from_pixel(2, 1, image::Rgba([255, 255, 255, 255]));
        im.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        recolor(&mut im, [18, 16, 17], [230, 230, 230], &[]);
        assert_eq!(&im.get_pixel(0, 0).0[..3], &[18, 16, 17]);
        assert_eq!(&im.get_pixel(1, 0).0[..3], &[230, 230, 230]);
    }

    /// A white page with a light "figure" in the middle: the figure keeps its colours.
    #[test]
    fn spares_images() {
        let mut im = RgbaImage::from_pixel(100, 50, image::Rgba([255, 255, 255, 255]));
        for y in 10..30 {
            for x in 40..80 {
                im.put_pixel(x, y, image::Rgba([250, 250, 250, 255]));
            }
        }
        im.put_pixel(5, 5, image::Rgba([0, 0, 0, 255]));
        let keep = keep_rects(&[[0.4, 0.2, 0.8, 0.6]], 100, 50);
        assert_eq!(keep, vec![[39, 9, 81, 32]]);
        recolor(&mut im, [18, 16, 17], [230, 230, 230], &keep);
        assert_eq!(
            &im.get_pixel(0, 0).0[..3],
            &[18, 16, 17],
            "page white: the ground"
        );
        assert_eq!(
            &im.get_pixel(5, 5).0[..3],
            &[230, 230, 230],
            "black text: the text"
        );
        assert_eq!(&im.get_pixel(60, 20).0[..3], &[250, 250, 250], "the figure");
    }
}
