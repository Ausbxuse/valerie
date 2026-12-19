//! Every past session's transcript held in memory (its row and its messages' words), kept by the
//! watcher as they change, so the list and a search across all of them read no file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use valerie_proto::past::{Pasts, ROWS};

use super::hit::words;
use super::transcript::Transcript;
use crate::agents::past::{is_transcript, transcripts};

pub struct Index {
    claude: PathBuf,
    files: HashMap<PathBuf, Transcript>,
}

impl Index {
    pub fn new(claude: PathBuf) -> Index {
        Index {
            claude,
            files: HashMap::new(),
        }
    }

    /// Finds every transcript again: new ones and those grown are read on, gone ones dropped.
    pub fn rescan(&mut self) {
        let found = transcripts(&self.claude);
        let mut files = std::mem::take(&mut self.files);
        for (path, _) in found {
            let mut t = files.remove(&path).unwrap_or_default();
            if t.read_on(&path) {
                self.files.insert(path, t);
            }
        }
    }

    /// `path` was written, made, moved or removed.
    pub fn touched(&mut self, path: &Path) {
        let name = path.file_name().map(|n| n.to_string_lossy());
        let projects = self.claude.join("projects");
        let in_project = path.parent().and_then(Path::parent) == Some(projects.as_path());
        if !in_project || !name.is_some_and(|n| is_transcript(&n)) {
            return;
        }
        let t = self.files.entry(path.to_path_buf()).or_default();
        if !t.read_on(path) {
            self.files.remove(path);
        }
    }

    /// The past sessions newest first, at most [`ROWS`]; with words, only those with a message
    /// holding them all.
    pub fn find(&self, query: &str) -> Pasts {
        let words = words(query);
        let mut all: Vec<(&PathBuf, &Transcript)> = self.files.iter().collect();
        all.sort_by(|a, b| b.1.updated.cmp(&a.1.updated).then_with(|| a.0.cmp(b.0)));
        let found = all.into_iter().filter_map(|(p, t)| t.past(p, &words));
        Pasts {
            items: found.take(ROWS).collect(),
        }
    }
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
