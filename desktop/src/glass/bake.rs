//! The baked backdrop's I/O: which wallpaper (VALERIE_WALLPAPER or GNOME's gsettings), its
//! decode and cover-crop, and the finished picture cached on disk. Blocking: run off the UI
//! thread.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

use image::{RgbaImage, imageops::FilterType};

use super::tone::{self, Px, REF_H, REF_W, Recipe, WORK_H, WORK_W};

/// Bumped when the recipe's code changes, so old cache files are not reused.
const VERSION: u32 = 1;

/// The wallpaper for the theme: VALERIE_WALLPAPER, else GNOME's picture-uri(-dark).
pub fn wallpaper(dark: bool) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("VALERIE_WALLPAPER") {
        return Some(PathBuf::from(p));
    }
    let key = if dark {
        "picture-uri-dark"
    } else {
        "picture-uri"
    };
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.background", key])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let path = PathBuf::from(percent_decode(
        s.trim().trim_matches('\'').strip_prefix("file://")?,
    ));
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    // GNOME's slideshow XML and friends are not pictures
    let picture = matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp");
    (path.exists() && picture).then_some(path)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        let escaped = hex
            .filter(|_| b[i] == b'%')
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(escaped.unwrap_or(b[i]));
        i += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The frosted picture (BGRA) of the theme's wallpaper toward `bg`, from the disk cache when
/// the wallpaper, recipe and colour are unchanged. None when there is no wallpaper.
pub fn bake(dark: bool, bg: Px) -> Option<RgbaImage> {
    let src = wallpaper(dark)?;
    let recipe = Recipe::for_theme(dark);
    let path = cache_dir().join(cache_key(&src, bg, &recipe));
    if let Some(hit) = image::open(&path).ok().map(|i| i.to_rgba8()) {
        return Some(hit);
    }
    let art = load_cover(&src)
        .map_err(|e| eprintln!("glass: wallpaper {}: {e}", src.display()))
        .ok()?;
    let picture = tone::picture(&tone::frost(art, bg, &recipe));
    let tmp = path.with_extension("tmp.png");
    let saved = fs::create_dir_all(cache_dir()).and_then(|_| {
        picture.save(&tmp).map_err(std::io::Error::other)?;
        fs::rename(&tmp, &path)
    });
    if let Err(e) = saved {
        eprintln!("glass: cache {}: {e}", path.display());
    }
    Some(picture)
}

/// `$XDG_CACHE_HOME/valerie` (`~/.cache/valerie`): the app's caches (glass bakes, previews).
pub fn cache_dir() -> PathBuf {
    let base = std::env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".cache")
        });
    base.join("valerie")
}

fn cache_key(src: &Path, bg: Px, recipe: &Recipe) -> String {
    let mut h = DefaultHasher::new();
    (VERSION, tone::OUT_W, tone::OUT_H, recipe).hash(&mut h);
    bg.map(|v| v.to_bits()).hash(&mut h);
    src.hash(&mut h);
    if let Ok(m) = fs::metadata(src) {
        m.len().hash(&mut h);
        let at = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        at.map(|d| d.as_nanos()).hash(&mut h);
    }
    format!("glass-{:016x}.png", h.finish())
}

/// Decode and cover-crop to the 16:9 reference frame, straight down to the work size.
fn load_cover(p: &Path) -> image::ImageResult<Vec<Px>> {
    let img = image::ImageReader::open(p)?
        .with_guessed_format()?
        .decode()?
        .to_rgb8();
    let (w, h) = img.dimensions();
    let scale = (REF_W as f32 / w as f32).max(REF_H as f32 / h as f32);
    let cw = ((REF_W as f32 / scale).round() as u32).min(w);
    let ch = ((REF_H as f32 / scale).round() as u32).min(h);
    let crop = image::imageops::crop_imm(&img, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image();
    let small = image::imageops::resize(&crop, WORK_W, WORK_H, FilterType::Triangle);
    Ok(small.pixels().map(|p| p.0.map(f32::from)).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_percent_escapes() {
        let cases = [
            ("/a%20b.png", "/a b.png"),
            ("/x%2", "/x%2"),
            ("/plain", "/plain"),
        ];
        for (s, want) in cases {
            assert_eq!(super::percent_decode(s), want);
        }
    }
}
