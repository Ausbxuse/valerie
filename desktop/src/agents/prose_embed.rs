//! A note's video, recording and PDF embeds (`![](clip.mp4)`; iter-864's md/media.rs): which a target is, by its extension, and what is drawn for it, made once off the UI thread: a video's still and length, a PDF's first page and page count (the viewers' stills), a recording's length.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui::{App, Asset, RenderImage};

use crate::viewers::video::fmt_time;
use crate::viewers::{Kind as Viewer, ffmpeg, kind_of, pdfium, picture, stills};

/// What an embed shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Video,
    Audio,
    Pdf,
}

/// The embed kind of a file named `name` (its query and fragment aside), by its extension.
pub fn kind(name: &str) -> Option<Kind> {
    let bare = Path::new(name.split(['?', '#']).next().unwrap_or(name));
    let ext = bare.extension()?.to_str()?.to_ascii_lowercase();
    match kind_of(bare) {
        Some(Viewer::Video) => Some(Kind::Video),
        Some(Viewer::Pdf) => Some(Kind::Pdf),
        _ => matches!(
            ext.as_str(),
            "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "oga" | "opus"
        )
        .then_some(Kind::Audio),
    }
}

/// What was made of an embed's file: its picture's size in px (a video's own, a PDF page's
/// rendered) and a label (a length, a page count).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    pub size: Option<(f32, f32)>,
    pub label: Option<String>,
}

static MADE: Mutex<Option<HashMap<(PathBuf, Kind), Made>>> = Mutex::new(None);

/// What was made of `path` so far; none while it is being made.
pub fn made(path: &Path, kind: Kind) -> Option<Made> {
    let made = MADE.lock().ok()?;
    made.as_ref()?.get(&(path.to_path_buf(), kind)).cloned()
}

/// A PDF's label, iter-864's.
fn pages(n: Option<usize>) -> String {
    match n {
        Some(1) => "PDF · 1 page".into(),
        Some(n) => format!("PDF · {n} pages"),
        None => "PDF".into(),
    }
}

/// An embed's picture (none for a recording), its `Made` kept for `made`.
pub struct Embedded;

impl Asset for Embedded {
    type Source = (PathBuf, Kind);
    type Output = Option<Arc<RenderImage>>;

    fn load(key: Self::Source, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        loaded(key)
    }
}

async fn loaded(key: (PathBuf, Kind)) -> Option<Arc<RenderImage>> {
    let (image, made) = make(&key.0, key.1);
    if let Ok(mut all) = MADE.lock() {
        all.get_or_insert_default().insert(key, made);
    }
    image
}

fn make(path: &Path, kind: Kind) -> (Option<Arc<RenderImage>>, Made) {
    // pdfium reads a file: a remote PDF's copy (a video is read through its address)
    let copy = (kind == Kind::Pdf).then(|| copied(path)).flatten();
    let path = copy.as_deref().unwrap_or(path);
    let still = |video| {
        let png = stills::still(path, video).ok()?;
        picture::decode(&png, false).ok()
    };
    match kind {
        Kind::Audio => {
            let label = ffmpeg::length(path).map(fmt_time);
            (None, Made { size: None, label })
        }
        Kind::Video => {
            let info = ffmpeg::probe(path).ok();
            let pic = still(true);
            let size = info
                .as_ref()
                .map(|i| i.size)
                .or(pic.as_ref().map(|p| p.size));
            let made = Made {
                size: size.map(|(w, h)| (w as f32, h as f32)),
                label: info.map(|i| fmt_time(i.duration)),
            };
            (pic.map(|p| p.image), made)
        }
        Kind::Pdf => {
            let n = futures::executor::block_on(pdfium::sizes(path));
            let n = n.ok().and_then(Result::ok).map(|s| s.len());
            let pic = still(false);
            let made = Made {
                size: pic.as_ref().map(|p| (p.size.0 as f32, p.size.1 as f32)),
                label: Some(pages(n)),
            };
            (pic.map(|p| p.image), made)
        }
    }
}

/// A copy here of the remote file at address `url`, made each time it is asked for; none for a
/// path on this machine, or when it can't be had.
fn copied(url: &Path) -> Option<PathBuf> {
    let url = url.to_str().filter(|u| u.starts_with("http"))?;
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    let copy = crate::glass::cache_dir()
        .join("remote")
        .join(format!("{:016x}", h.finish()));
    let bytes = crate::client::get_bytes(url).ok()?;
    std::fs::create_dir_all(copy.parent()?).ok()?;
    std::fs::write(&copy, bytes).ok()?;
    Some(copy)
}

#[cfg(test)]
mod tests {
    use super::{Kind, kind, pages};

    #[test]
    fn kinds_by_extension() {
        let check = [
            ("clips/a.MP4", Some(Kind::Video)),
            ("https://h/v.webm?t=3#x", Some(Kind::Video)),
            ("talk.opus", Some(Kind::Audio)),
            ("song.ogg", Some(Kind::Audio)),
            ("paper.pdf", Some(Kind::Pdf)),
            ("beds.png", None),
            ("notes.md", None),
            ("README", None),
        ];
        for (name, want) in check {
            assert_eq!(kind(name), want, "{name}");
        }
        assert_eq!(pages(Some(1)), "PDF · 1 page");
        assert_eq!(pages(Some(12)), "PDF · 12 pages");
        assert_eq!(pages(None), "PDF");
    }
}
