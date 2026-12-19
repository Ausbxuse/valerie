//! A reply's or note's pictures (`![alt](src)`; a note's `![[file.png]]` once `wiki::linked` made it one): each read as its own block, and where its file is.

use std::path::{Path, PathBuf};

use super::{Block, Walk};
use crate::agents::attachments::model::unescape;

/// A picture as written: its alt text and its target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub alt: String,
    pub src: String,
}

/// Where a picture's file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Src {
    /// A file on the note's machine.
    File(PathBuf),
    /// http(s).
    Web(String),
}

impl Walk {
    /// A picture starts: the text before it ends its own block.
    pub(super) fn image(&mut self, src: &str) {
        self.flush();
        self.image = Some(Picture {
            alt: String::new(),
            src: src.into(),
        });
    }

    pub(super) fn alt(&mut self, text: &str) {
        if let Some(p) = self.image.as_mut() {
            p.alt.push_str(text);
        }
    }

    pub(super) fn image_end(&mut self) {
        if let Some(p) = self.image.take() {
            self.out.push(Block::Image(p));
        }
    }
}

/// The picture `target` names (`place`); None for a file that isn't a picture.
pub fn source(target: &str, dir: Option<&Path>) -> Option<Src> {
    let t = target.trim();
    is_picture(t.split(['?', '#']).next().unwrap_or(t)).then(|| place(t, dir))?
}

/// The file `target` names, written in a note in `dir` (or a reply: `None`): a web address,
/// an absolute path or `file://`, else relative to `dir`, `%20`-style escapes decoded. None for
/// another scheme or a relative path without a folder.
pub fn place(target: &str, dir: Option<&Path>) -> Option<Src> {
    let t = target.trim();
    let bare = t.split(['?', '#']).next().unwrap_or(t);
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(Src::Web(t.to_string()));
    }
    let path = unescape(bare.strip_prefix("file://").unwrap_or(bare));
    let scheme = path.split_once(':').is_some_and(|(s, _)| !s.contains('/'));
    match (path.starts_with('/'), dir) {
        (true, _) => Some(Src::File(PathBuf::from(path))),
        (false, Some(dir)) if !scheme => Some(Src::File(dir.join(path))),
        _ => None,
    }
}

/// A file the pictures' decoder reads, by its extension.
pub fn is_picture(name: &str) -> bool {
    let ext = Path::new(name).extension().and_then(|e| e.to_str());
    let ext = ext.map(str::to_ascii_lowercase).unwrap_or_default();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg"
    )
}

#[cfg(test)]
mod tests {
    use super::super::{Block, blocks};
    use super::{Picture, Src, source};
    use std::path::Path;

    #[test]
    fn pictures_are_their_own_blocks() {
        let b = blocks("Before ![a cat](cat.png) after\n\n- ![](x.jpg)");
        let pic = |alt: &str, src: &str| {
            Block::Image(Picture {
                alt: alt.into(),
                src: src.into(),
            })
        };
        assert!(matches!(&b[0], Block::Para(s) if s[0].text == "Before "));
        assert_eq!(b[1], pic("a cat", "cat.png"));
        assert!(matches!(&b[2], Block::Para(s) if s[0].text == " after"));
        assert_eq!(b[4], pic("", "x.jpg"));
        let table = blocks("| a |\n|---|\n| ![x](y.png) |");
        assert!(matches!(&table[..], [Block::Table { .. }]), "kept as text");
    }

    #[test]
    fn targets_resolve_against_the_note() {
        let dir = Some(Path::new("/v/notes"));
        let file = |p: &str| Some(Src::File(p.into()));
        let cases = [
            ("img/a b.png", dir, file("/v/notes/img/a b.png")),
            ("img/a%20b.PNG", dir, file("/v/notes/img/a b.PNG")),
            ("/tmp/x.svg", None, file("/tmp/x.svg")),
            ("file:///tmp/x.webp", None, file("/tmp/x.webp")),
            (
                "https://e.org/p.jpg?s=2",
                None,
                Some(Src::Web("https://e.org/p.jpg?s=2".into())),
            ),
            ("x.png", None, None),
            ("data:x.png", dir, None),
            ("notes.md", dir, None),
            ("", dir, None),
        ];
        for (target, dir, want) in cases {
            assert_eq!(source(target, dir), want, "{target:?}");
        }
    }
}
