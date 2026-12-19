//! The vault feature's wire types: Home.md's lines as the todo column draws them, the changes
//! made to them, and Home.md's kept versions.

use serde::{Deserialize, Serialize};

/// What a line of Home.md is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    /// A task: `- [ ] words` or `- [x] words`.
    Todo,
    /// A list item that is no task: a thought.
    Note,
    Heading,
    Blank,
    /// Anything else (a paragraph).
    Text,
}

/// One line of Home.md, in the file's order.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct TodoLine {
    /// The line as it is in the file.
    pub raw: String,
    pub kind: LineKind,
    /// How deep it sits, as the phone counts: a tab or four spaces per level.
    pub depth: usize,
    /// Its words: no list mark, box, dates or repeat; a heading's title.
    pub text: String,
    /// A task's box; `None` for any other line.
    pub done: Option<bool>,
    /// The day a ticked task was done (`YYYY-MM-DD`): its `✅ date`, else its tick in Home.times.
    pub done_on: Option<String>,
}

/// A line as the client saw it: where it was and what it said. The server finds it there, or
/// else the nearest line that says the same; a line that no longer says it is a conflict.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct At {
    pub line: usize,
    pub raw: String,
}

/// Where a line goes.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Top,
    /// After the last line that isn't blank, where the phone adds a jot.
    End,
    After(At),
}

/// One change to Home.md (`POST /todos/op`). The answer is the change that undoes it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TodoOp {
    /// `raw`: the whole line, as it goes in the file.
    Add {
        place: Place,
        raw: String,
    },
    /// The line's words made `words`; its mark, box, dates and repeat kept.
    Reword {
        at: At,
        words: String,
    },
    /// The whole line made `raw`.
    Replace {
        at: At,
        raw: String,
    },
    /// A task's box ticked (`done`) or not.
    Toggle {
        at: At,
        done: bool,
    },
    /// The line taken out of Home.md (and kept in the vault's `.trash`).
    Remove {
        at: At,
    },
    Move {
        at: At,
        place: Place,
    },
}

/// A kept version of Home.md (`GET /todos/history`), newest first.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Version {
    /// Its file name in `.valkrie/history/Home.md/`, starting with when it was replaced:
    /// `2026-12-13 140205.md`.
    pub name: String,
    /// What the next version changed (`ticked "Tea"`, `added 2, removed 1`).
    pub summary: String,
}

/// `POST /todos/restore`: puts this version back (the current one is kept first).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Restore {
    pub name: String,
}

/// A note that links to the asked one (`GET /vault/backlinks`): its first link there.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Backlink {
    /// The linking note, from the vault's root (`notes/Garden.md`).
    pub path: String,
    /// The linking line (1-based).
    pub line: usize,
    /// The linking note's title: its first `# ` heading, else its file name.
    pub name: String,
    /// The sentence around the link, read as plain text, the link shown as the asked note's title.
    pub quote: String,
    /// Where that title is in `quote` (byte range).
    pub hl: (usize, usize),
    /// When the linking note was last written (Unix seconds).
    pub modified: u64,
}

/// `GET /vault/backlinks?path=`: the asked note as found in the vault (from its root; empty when
/// it isn't there) and the notes linking to it, newest first.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Backlinks {
    pub note: String,
    pub links: Vec<Backlink>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ops_round_trip() {
        let at = At {
            line: 3,
            raw: "- [ ] Tea".into(),
        };
        let ops = [
            TodoOp::Add {
                place: Place::After(at.clone()),
                raw: "- [ ] Milk".into(),
            },
            TodoOp::Toggle {
                at: at.clone(),
                done: true,
            },
            TodoOp::Move {
                at,
                place: Place::Top,
            },
        ];
        for op in ops {
            let json = serde_json::to_string(&op).unwrap();
            assert_eq!(serde_json::from_str::<TodoOp>(&json).unwrap(), op, "{json}");
        }
    }
}
