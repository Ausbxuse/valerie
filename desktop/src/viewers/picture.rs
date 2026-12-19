//! Decoding a picture into what gpui draws: PNG, JPEG, WebP and a GIF's first frame by the
//! `image` crate, SVG by resvg, each as BGRA at most `MAX_SIDE` px on its longer side.

use std::path::Path;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Frame, RgbaImage};
use resvg::{tiny_skia, usvg};

/// Longer side of a decoded picture; larger ones are scaled down (the GPU's texture limit, and
/// no screen shows more).
const MAX_SIDE: u32 = 4096;
/// An SVG is drawn this many px on its longer side (it has no pixels of its own).
const SVG_SIDE: f32 = 2048.0;

/// A decoded picture: its size in px as drawn, and the file's own size (a large photo is
/// drawn smaller, an SVG larger).
pub struct Picture {
    pub image: Arc<RenderImage>,
    pub size: (u32, u32),
    pub natural: (u32, u32),
}

/// Decodes `path` (off the UI thread: it reads and decodes the whole file).
pub fn decode(path: &Path, svg: bool) -> Result<Picture, String> {
    let (rgba, natural) = if svg { draw_svg(path)? } else { raster(path)? };
    Ok(picture(rgba, natural))
}

/// An RGBA image as gpui's BGRA `RenderImage`.
pub fn bgra(mut rgba: RgbaImage) -> Arc<RenderImage> {
    rgba.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![Frame::new(rgba)]))
}

fn picture(rgba: RgbaImage, natural: (u32, u32)) -> Picture {
    let size = rgba.dimensions();
    let image = bgra(rgba);
    Picture {
        image,
        size,
        natural,
    }
}

fn raster(path: &Path) -> Result<(RgbaImage, (u32, u32)), String> {
    let img = image::open(path).map_err(|e| e.to_string())?;
    let natural = (img.width(), img.height());
    let img = if img.width().max(img.height()) > MAX_SIDE {
        img.thumbnail(MAX_SIDE, MAX_SIDE)
    } else {
        img
    };
    Ok((img.into_rgba8(), natural))
}

fn draw_svg(path: &Path) -> Result<(RgbaImage, (u32, u32)), String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let tree =
        usvg::Tree::from_data(&data, &usvg::Options::default()).map_err(|e| e.to_string())?;
    let size = tree.size();
    let natural = (size.width().round() as u32, size.height().round() as u32);
    let k = SVG_SIDE / size.width().max(size.height());
    Ok((svg_rgba(&tree, k)?, natural))
}

/// `tree` drawn `k` px to its px, straight (not premultiplied) RGBA.
pub fn svg_rgba(tree: &usvg::Tree, k: f32) -> Result<RgbaImage, String> {
    let size = tree.size();
    let (w, h) = (
        (size.width() * k).ceil() as u32,
        (size.height() * k).ceil() as u32,
    );
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or("an empty SVG")?;
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let (w, h) = (pixmap.width(), pixmap.height());
    // tiny-skia's pixels are premultiplied; gpui's are not
    let mut bytes = pixmap.take();
    for px in bytes.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = (u16::from(*c) * 255 / a).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(w, h, bytes).ok_or_else(|| "a short SVG render".into())
}

#[cfg(test)]
mod tests {
    use super::decode;
    use image::{Rgba, RgbaImage};
    use std::path::Path;

    fn shots() -> std::path::PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/viewers-shots");
        std::fs::create_dir_all(&dir).expect("shots dir");
        dir
    }

    #[test]
    fn pictures_decode_to_bgra() {
        let dir = shots();
        let png = dir.join("red.png");
        RgbaImage::from_pixel(30, 20, Rgba([255, 0, 0, 255]))
            .save(&png)
            .unwrap();
        let p = decode(&png, false).expect("png");
        assert_eq!((p.size, p.natural), ((30, 20), (30, 20)));
        let bytes = p.image.as_bytes(0).expect("one frame");
        assert_eq!(&bytes[..4], &[0, 0, 255, 255], "red in BGRA order");

        let svg = dir.join("disc.svg");
        let body = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <circle cx="10" cy="10" r="10" fill="#00ff00"/></svg>"##;
        std::fs::write(&svg, body).unwrap();
        let s = decode(&svg, true).expect("svg");
        assert_eq!(s.size, (2048, 1024), "drawn large, its aspect kept");
        assert_eq!(s.natural, (40, 20), "its own size for the header");
        let bytes = s.image.as_bytes(0).unwrap();
        let centre = (512 * 2048 + 512) * 4;
        assert_eq!(&bytes[centre..centre + 4], &[0, 255, 0, 255]);
        assert!(decode(&dir.join("missing.png"), false).is_err());
    }
}
