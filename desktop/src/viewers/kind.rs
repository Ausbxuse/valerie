//! Which viewer opens a file, by its extension: PDF, picture, SVG, video, or typst shown as its PDF.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    /// Decoded by the `image` crate (a GIF shows its first frame).
    Image,
    /// Drawn by resvg.
    Svg,
    /// Frames from ffmpeg, sound from mpv.
    Video,
    /// Compiled by typst, then shown as a PDF.
    Typst,
}

/// The viewer for `path`; `None` when no viewer shows it (text opens in the editor).
pub fn of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let kind = match ext.as_str() {
        "pdf" => Kind::Pdf,
        "png" | "jpg" | "jpeg" | "gif" | "webp" => Kind::Image,
        "svg" => Kind::Svg,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "ogv" => Kind::Video,
        "typ" => Kind::Typst,
        _ => return None,
    };
    Some(kind)
}

#[cfg(test)]
mod tests {
    use super::{Kind, of};
    use std::path::Path;

    #[test]
    fn kinds_by_extension() {
        let check = [
            ("paper.PDF", Some(Kind::Pdf)),
            ("a/b.jpeg", Some(Kind::Image)),
            ("anim.gif", Some(Kind::Image)),
            ("logo.svg", Some(Kind::Svg)),
            ("clip.webm", Some(Kind::Video)),
            ("thesis.typ", Some(Kind::Typst)),
            ("main.rs", None),
            (".bashrc", None),
            ("Makefile", None),
        ];
        for (name, want) in check {
            assert_eq!(of(Path::new(name)), want, "{name}");
        }
    }
}
