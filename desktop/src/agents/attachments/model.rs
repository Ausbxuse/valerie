//! The composer's attachments as state: pictures, files and long pastes held above the text,
//! what a paste becomes, and the message they make with the typed words.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A paste longer than this (characters) is one "Pasted text" card, not a wall of text.
pub const BIG_PASTE: usize = 800;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A picture's bytes (PNG, JPEG, GIF or WebP), uploaded when the message is sent.
    Image(Arc<Vec<u8>>),
    /// A file or folder, sent as its path.
    File(PathBuf),
    /// A long paste, sent as a fenced block.
    Pasted(String),
    /// Lines of a file sent from the editor (`ga`), at `path:first-last`, as a fenced block.
    Quote(String, String),
}

/// What a Ctrl-v of text does.
#[derive(Debug, PartialEq)]
pub enum Paste {
    /// Typed into the box as it is.
    Type,
    /// Copied files (`file://` lines): cards.
    Files(Vec<PathBuf>),
    /// Long: one card.
    Big,
}

/// What a send took from the box (the typed words and the cards), kept to put back when the
/// send fails.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub typed: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attachments {
    pub items: Vec<Item>,
    /// The card whose preview is open, and what it shows.
    pub preview: Option<(usize, super::preview::Preview)>,
}

impl Attachments {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn add(&mut self, item: Item) {
        if !self.items.contains(&item) {
            self.items.push(item);
        }
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.items.len() {
            self.items.remove(i);
            self.preview = None;
        }
    }

    /// Backspace with the caret at the start of the box: the last card goes.
    pub fn backspace(&mut self, cursor: usize) -> bool {
        cursor == 0 && self.items.pop().is_some()
    }

    /// Another agent's cards in, the shown one's out (its preview closed).
    pub fn swap(&mut self, items: Vec<Item>) -> Vec<Item> {
        self.preview = None;
        std::mem::replace(&mut self.items, items)
    }

    /// A failed send's cards back, in front of any added since (none twice).
    pub fn restore(&mut self, items: Vec<Item>) {
        let since = std::mem::replace(&mut self.items, items);
        for item in since {
            self.add(item);
        }
    }

    /// Empties the cards for a send: the message's text (the typed words, then the files and
    /// pastes) and the pictures to upload, whose paths `valerie_proto::images::with_images`
    /// appends once the server kept them.
    pub fn take(&mut self, typed: &str) -> (String, Vec<Arc<Vec<u8>>>) {
        let items = std::mem::take(&mut self.items);
        self.preview = None;
        let mut images = Vec::new();
        let mut context = String::new();
        for item in items {
            match item {
                Item::Image(bytes) => images.push(bytes),
                Item::File(path) => context.push_str(&format!("\n- `{}`", path.display())),
                Item::Pasted(text) => context.push_str(&pasted_block(&text)),
                Item::Quote(at, text) => {
                    context.push_str(&format!("\n- `{at}`{}", pasted_block(&text)))
                }
            }
        }
        let mut text = typed.trim_end().to_owned();
        if text.trim().is_empty() && !context.is_empty() {
            text = "Please look at this context.".into();
        } else if text.trim().is_empty() && !images.is_empty() {
            text = "Please look at the attached images.".into();
        }
        if !context.is_empty() {
            text.push_str("\n\nContext:");
            text.push_str(&context);
        }
        (text, images)
    }
}

/// What pasting `text` does.
pub fn paste(text: &str) -> Paste {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let files: Vec<PathBuf> = lines
        .iter()
        .filter_map(|l| l.strip_prefix("file://"))
        .map(|p| PathBuf::from(unescape(p)))
        .collect();
    if !files.is_empty() && files.len() == lines.len() {
        Paste::Files(files)
    } else if text.chars().count() > BIG_PASTE {
        Paste::Big
    } else {
        Paste::Type
    }
}

/// Whether the file is a picture the server keeps (by its extension).
pub fn is_image(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp"
    )
}

pub fn line_count(text: &str) -> usize {
    text.trim_end_matches('\n').lines().count().max(1)
}

fn pasted_block(text: &str) -> String {
    let n = line_count(text);
    let fence = if text.contains("```") { "````" } else { "```" };
    let s = if n == 1 { "" } else { "s" };
    let body = text.trim_end_matches('\n');
    format!("\n\nPasted text ({n} line{s}):\n{fence}text\n{body}\n{fence}")
}

/// `%20` and friends in a `file://` URI (or a note's picture path).
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (b[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
