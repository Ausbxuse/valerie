//! The vault's link index: each note's title, age and linking lines, read once at start and then
//! per note as the watch sees it written; asked, the notes that link to a note.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use valerie_proto::vault::{Backlink, Backlinks};

use super::links::{self, Link};

/// Notes past this size are not read for links.
const BIG: u64 = 1 << 20;
/// How deep and how many notes the start scan goes.
const DEPTH: usize = 12;
const MAX: usize = 20_000;

struct Note {
    title: String,
    modified: u64,
    /// Lines holding a link: (1-based line, its text).
    lines: Vec<(usize, String)>,
}

pub struct Index {
    root: PathBuf,
    notes: Mutex<HashMap<PathBuf, Note>>,
}

/// A Markdown note's name.
pub fn is_note(name: &str) -> bool {
    !name.starts_with('.') && (name.ends_with(".md") || name.ends_with(".markdown"))
}

impl Index {
    /// An empty index of the vault at `root`; `refresh_dir("")` reads it.
    pub fn new(root: PathBuf) -> Index {
        Index {
            root,
            notes: Mutex::new(HashMap::new()),
        }
    }

    /// The note at `rel` (from the root) read again; forgotten when it is gone.
    pub fn refresh(&self, rel: &Path) {
        let note = read(&self.root.join(rel));
        let mut notes = self.notes.lock().unwrap_or_else(|e| e.into_inner());
        match note {
            Some(note) => notes.insert(rel.to_path_buf(), note),
            None => notes.remove(rel),
        };
    }

    /// Every note under the folder `rel` read again (it was made, moved in or out).
    pub fn refresh_dir(&self, rel: &Path) {
        self.notes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|p, _| !p.starts_with(rel));
        let mut found = Vec::new();
        notes_under(&self.root.join(rel), 0, &mut found);
        for p in found {
            self.refresh(&rel.join(p));
        }
    }

    /// The notes linking to the note at `asked` (absolute, or from the root).
    pub fn backlinks(&self, asked: &str) -> Backlinks {
        let notes = self.notes.lock().unwrap_or_else(|e| e.into_inner());
        let Some(note) = self.find(&notes, Path::new(asked)) else {
            return Backlinks::default();
        };
        let name = notes
            .get(&note)
            .map_or_else(String::new, |n| n.title.clone());
        let mut out: Vec<Backlink> = notes
            .iter()
            .filter(|(p, _)| **p != note)
            .filter_map(|(p, n)| first_link(p, n, &note, &name))
            .collect();
        out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.path.cmp(&b.path)));
        Backlinks {
            note: note.to_string_lossy().into_owned(),
            links: out,
        }
    }

    /// The note `asked` names: under the root, else the longest tail of it that is a note here
    /// (an app's own copy of the vault sits elsewhere).
    fn find(&self, notes: &HashMap<PathBuf, Note>, asked: &Path) -> Option<PathBuf> {
        let asked = links::normalize(asked);
        if let Ok(rel) = asked.strip_prefix(&self.root) {
            return notes.contains_key(rel).then(|| rel.to_path_buf());
        }
        let parts: Vec<_> = asked.components().collect();
        (0..parts.len())
            .map(|i| parts[i..].iter().collect::<PathBuf>())
            .find(|tail| tail.is_relative() && notes.contains_key(tail))
    }
}

/// `from`'s first link to `note`, as its backlink.
fn first_link(from: &Path, n: &Note, note: &Path, name: &str) -> Option<Backlink> {
    let dir = from.parent().unwrap_or(Path::new(""));
    n.lines.iter().find_map(|(line, text)| {
        let (r, ..) = links::links(text)
            .into_iter()
            .find(|(_, k, _)| links::points_at(*k, dir, note))?;
        let (quote, hl) = links::quote(text, r, name);
        Some(Backlink {
            path: from.to_string_lossy().into_owned(),
            line: *line,
            name: n.title.clone(),
            quote,
            hl: (hl.start, hl.end),
            modified: n.modified,
        })
    })
}

fn read(path: &Path) -> Option<Note> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    if meta.len() > BIG {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let mut fenced = false;
    let mut lines = Vec::new();
    for (i, l) in text.lines().enumerate() {
        let t = l.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
        }
        let linking = || links::links(l).iter().any(|(_, k, _)| *k != Link::Image);
        if !fenced && linking() {
            lines.push((i + 1, l.to_string()));
        }
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    Some(Note {
        title: links::title(&text, path),
        modified: modified.map_or(0, |d| d.as_secs()),
        lines,
    })
}

/// The notes under `dir`, from it, skipping hidden folders.
fn notes_under(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(kind) = e.file_type() else { continue };
        if out.len() >= MAX || name.starts_with('.') {
            continue;
        }
        if kind.is_dir() && depth < DEPTH {
            let mut sub = Vec::new();
            notes_under(&e.path(), depth + 1, &mut sub);
            out.extend(sub.into_iter().map(|p| Path::new(&name).join(p)));
        } else if kind.is_file() && is_note(&name) {
            out.push(PathBuf::from(name));
        }
    }
}
