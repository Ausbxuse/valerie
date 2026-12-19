//! The preview pane's stills, as iter-864's: a PDF's first page (pdfium) and a frame of a video
//! (ffmpeg, 3 s in past black intros, else the first) rendered once into a PNG in
//! `~/.cache/valerie/previews`, keyed by the file's path, mtime and size, so a revisit decodes it.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::layout::Rotation;
use super::{pdfium, tools};

/// The still's longer side in px (iter-864's preview box, capped as its disk copies).
const SIDE: u32 = 900;

/// The PNG of `path`'s still (`video`: a frame, else a PDF's first page), rendered when not cached.
pub fn still(path: &Path, video: bool) -> Result<PathBuf, String> {
    let out = cached(path, video);
    if out.is_file() {
        return Ok(out);
    }
    let dir = out.parent().ok_or("no cache folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = out.with_extension(format!("{}.tmp.png", std::process::id()));
    match video {
        true => frame(path, &tmp, Some("3")).or_else(|_| frame(path, &tmp, None)),
        false => first_page(path, &tmp),
    }?;
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn cached(path: &Path, video: bool) -> PathBuf {
    let mut h = DefaultHasher::new();
    (path, video, SIDE).hash(&mut h);
    if let Ok(m) = std::fs::metadata(path) {
        (m.modified().ok(), m.len()).hash(&mut h);
    }
    let name = format!("{:016x}.png", h.finish());
    crate::glass::cache_dir().join("previews").join(name)
}

fn first_page(path: &Path, out: &Path) -> Result<(), String> {
    let sizes = futures::executor::block_on(pdfium::sizes(path)).map_err(|e| e.to_string())??;
    let (w, h) = sizes[0];
    let width = match w >= h {
        true => SIDE,
        false => (SIDE as f32 * w / h).round() as u32,
    };
    let job = pdfium::render(path, 0, width, Rotation(0), None);
    let page = futures::executor::block_on(job).map_err(|e| e.to_string())??;
    page.image
        .save_with_format(out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
}

fn frame(path: &Path, out: &Path, seek: Option<&str>) -> Result<(), String> {
    let scale =
        format!("scale='min({SIDE},iw)':'min({SIDE},ih)':force_original_aspect_ratio=decrease");
    let mut c = Command::new(tools::ffmpeg());
    c.args(["-v", "error", "-nostdin", "-y"]);
    if let Some(s) = seek {
        c.args(["-ss", s]);
    }
    c.arg("-i").arg(path);
    c.args([
        "-frames:v",
        "1",
        "-vf",
        &scale,
        "-f",
        "image2",
        "-c:v",
        "png",
    ]);
    let done = c.arg(out).stdin(Stdio::null()).output();
    let done = done.map_err(|e| format!("ffmpeg: {e}"))?;
    match out.is_file() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&done.stderr)
            .lines()
            .last()
            .unwrap_or("no frame")
            .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::still;
    use crate::viewers::tools;
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn a_video_still_is_rendered_once() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/stills-test");
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mkv");
        let made = Command::new(tools::ffmpeg())
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=d=1:s=320x240:r=10",
            ])
            .arg(&clip)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            return; // no ffmpeg here
        }
        let png = still(&clip, true).unwrap();
        let first = std::fs::metadata(&png).unwrap().modified().unwrap();
        assert_eq!(image::image_dimensions(&png).unwrap(), (320, 240));
        let again = still(&clip, true).unwrap();
        assert_eq!(std::fs::metadata(again).unwrap().modified().unwrap(), first);
    }
}
