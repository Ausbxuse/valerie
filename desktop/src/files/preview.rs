//! The preview pane's content for the selected file (read off the UI thread): a folder's rows
//! come from the listings; a picture is drawn by gpui from its path, a PDF's first page and a
//! video's frame from their cached stills; text shows its first lines; anything else its kind
//! and size.

use std::io::Read;
use std::path::{Path, PathBuf};

use super::listing::human_size;
use crate::viewers::{Kind, kind_of};

/// Bytes of a text file read for its preview.
const TEXT_BYTES: usize = 16 * 1024;
/// Lines of it shown.
pub const TEXT_LINES: usize = 120;

#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    Text(Vec<String>),
    Picture(PathBuf),
    /// A file the pane does not draw: its kind word and size ("PDF · 2.1 MB").
    About(String),
}

/// The preview of the file at `path` (blocking).
pub fn read(path: &Path) -> Preview {
    let size = std::fs::metadata(path).map_or(0, |m| m.len());
    match kind_of(path) {
        Some(Kind::Image | Kind::Svg) => return Preview::Picture(path.to_path_buf()),
        Some(k @ (Kind::Pdf | Kind::Video)) => {
            return match crate::viewers::stills::still(path, k == Kind::Video) {
                Ok(png) => Preview::Picture(png),
                Err(_) => Preview::About(format!("{} · {}", word(k), human_size(size))),
            };
        }
        Some(k) if k != Kind::Typst => {
            return Preview::About(format!("{} · {}", word(k), human_size(size)));
        }
        _ => {}
    }
    let mut buf = Vec::with_capacity(TEXT_BYTES);
    let read =
        std::fs::File::open(path).and_then(|f| f.take(TEXT_BYTES as u64).read_to_end(&mut buf));
    if let Err(e) = read {
        return Preview::About(e.to_string());
    }
    text(&buf).unwrap_or_else(|| Preview::About(format!("binary · {}", human_size(size))))
}

/// Text lines when `bytes` look like text (no NUL; a cut UTF-8 tail is dropped).
fn text(bytes: &[u8]) -> Option<Preview> {
    if bytes.contains(&0) {
        return None;
    }
    let s = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?,
        Err(_) => return None,
    };
    let lines = s.lines().take(TEXT_LINES).map(|l| l.replace('\t', "    "));
    Some(Preview::Text(lines.collect()))
}

fn word(k: Kind) -> &'static str {
    match k {
        Kind::Pdf => "PDF",
        Kind::Video => "video",
        _ => "picture",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_binary_and_cut_utf8() {
        assert_eq!(
            text(b"a\tb\nc"),
            Some(Preview::Text(vec!["a    b".into(), "c".into()]))
        );
        assert_eq!(text(b"\x00ELF"), None);
        let cut = "é".as_bytes();
        assert_eq!(text(&[b'x', cut[0]]), Some(Preview::Text(vec!["x".into()])));
        assert_eq!(text(&[0xff, b'a']), None);
    }

    #[test]
    fn kinds_by_extension() {
        assert_eq!(
            read(Path::new("/x/a.png")),
            Preview::Picture("/x/a.png".into())
        );
        assert!(
            matches!(read(Path::new("/nope/a.pdf")), Preview::About(s) if s.starts_with("PDF"))
        );
    }
}
