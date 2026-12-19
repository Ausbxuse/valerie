//! A list read into `Block::Item`s: each item's marker (bullet, number, or a task's disc) and depth, and the block loose text starts in.

use super::{Block, Walk};

/// What leads a list item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    Number(u64),
    /// A list item's second paragraph: indented, no marker.
    None,
    /// A task (`- [ ]`, `- [x]` when done): a disc in the marker's place.
    Task(bool),
}

impl Walk {
    pub(super) fn item(&mut self) {
        self.flush();
        let marker = match self.lists.last_mut() {
            Some(Some(n)) => {
                *n += 1;
                Marker::Number(*n - 1)
            }
            _ => Marker::Bullet,
        };
        let depth = u8::try_from(self.lists.len()).unwrap_or(u8::MAX);
        self.cur = Some(Block::Item {
            depth,
            marker,
            spans: Vec::new(),
            first: std::mem::take(&mut self.list_opened),
            panel: self.callout.map(|k| (k, false)),
        });
    }

    /// The block loose text starts: a quote's, a footnote's, a callout's, a list item's next
    /// paragraph, or a paragraph.
    pub(super) fn context_block(&self) -> Block {
        if self.quotes > 0 {
            Block::Quote(self.quotes, Vec::new())
        } else if let (Some(label), true) = (&self.foot, self.lists.is_empty()) {
            self.foot_block(label)
        } else if let (Some(kind), true) = (self.callout, self.lists.is_empty()) {
            Block::Callout {
                kind,
                spans: Vec::new(),
                head: false,
                last: false,
            }
        } else if self.lists.is_empty() {
            Block::Para(Vec::new())
        } else {
            let depth = u8::try_from(self.lists.len()).unwrap_or(u8::MAX);
            Block::Item {
                depth,
                marker: Marker::None,
                spans: Vec::new(),
                first: false,
                panel: self.callout.map(|k| (k, false)),
            }
        }
    }

    /// The item just opened is a task: its disc replaces the bullet.
    pub(super) fn task(&mut self, done: bool) {
        if let Some(Block::Item { marker, .. }) = self.cur.as_mut() {
            *marker = Marker::Task(done);
        }
    }
}
