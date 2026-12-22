//! One transcript as the index holds it: its row so far and its messages' words, read on from
//! where it was last read when it grows, again from the start when it was rewritten shorter.

use std::io::BufRead;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::Value;
use valerie_proto::past::Past;

use super::head::Head;
use super::hit::{self, Said};
use crate::agents::follow::open_at;

#[derive(Default)]
pub struct Transcript {
    /// Bytes read: up to the end of its last whole line.
    offset: u64,
    /// When it last changed (unix seconds).
    pub updated: u64,
    head: Head,
    said: Vec<Said>,
}

impl Transcript {
    /// Reads what was written to `path` since; `false` when it can't be read (it's gone).
    pub fn read_on(&mut self, path: &Path) -> bool {
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        if meta.len() < self.offset {
            *self = Transcript::default();
        }
        let at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        self.updated = at.map_or(0, |d| d.as_secs());
        if meta.len() == self.offset {
            return true;
        }
        let Some(mut file) = open_at(path, self.offset) else {
            return true;
        };
        let mut line = Vec::new();
        while let Ok(n @ 1..) = file.read_until(b'\n', &mut line) {
            if !line.ends_with(b"\n") {
                break; // still being written: read again when it is whole
            }
            if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                self.see(&v);
            }
            self.offset += n as u64;
            line.clear();
        }
        true
    }

    fn see(&mut self, v: &Value) {
        self.head.see(v);
        if matches!(v["type"].as_str(), Some("user" | "assistant")) {
            self.said.extend(Said::of(&v["message"]["content"]));
        }
    }

    /// Its row, when it is a conversation and holds every one of `words` in one message (none:
    /// every conversation), with that message's line as its hit.
    pub fn past(&self, path: &Path, words: &[String]) -> Option<Past> {
        let mut past = self.head.past(path, self.updated)?;
        if !words.is_empty() {
            past.hit = hit::hit(&self.said, words)?;
        }
        Some(past)
    }
}
