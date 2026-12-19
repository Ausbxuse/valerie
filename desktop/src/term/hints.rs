//! Terminal hints (C-f f): every URL, and every path that exists (here, or on the pane's host in one batched check), on the screen gets a label; typing a label opens it (URLs in the browser column, paths in the files' opener).

use std::path::{Path, PathBuf};

use alacritty_terminal::{
    Term,
    grid::Dimensions,
    index::{Column, Line},
    term::cell::Flags,
};

/// What a label opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    /// A file, at a line (1-based) when its name is followed by one.
    Path(PathBuf, Option<u32>),
}

/// One label on the grid: screen row, first and past-last column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub label: String,
    pub row: usize,
    pub c0: usize,
    pub c1: usize,
    pub target: Target,
}

/// What a typed key did.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Exit,
    Open(Target),
}

/// Hint mode on one terminal: the labels and what has been typed of one.
pub struct Hints {
    pub items: Vec<Hint>,
    pub typed: String,
}

const ALPHABET: &str = "asdfghjklqwertyuiopzxcvbnm";

/// A target on the screen before its path is checked: row, first and past-last column.
pub type Span = (usize, usize, usize, Target);

/// The URLs and path-like words on `term`'s visible screen, paths joined to `cwd` (not yet
/// checked: the check is one batch, here or on the pane's host).
pub fn spans<T>(term: &Term<T>, cwd: &Path) -> Vec<Span> {
    let offset = term.grid().display_offset() as i32;
    let mut spans = Vec::new();
    for row in 0..term.screen_lines() {
        let line = &term.grid()[Line(row as i32 - offset)];
        let mut text = String::new();
        let mut at = Vec::new();
        for c in 0..term.columns() {
            let cell = &line[Column(c)];
            if !cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                text.push(cell.c);
                at.push(c);
            }
        }
        for (s, e, t) in scan(&text, |_| true) {
            let target = match t {
                Target::Path(p, line) => Target::Path(cwd.join(p), line),
                url => url,
            };
            spans.push((row, at[s], at[e - 1] + 1, target));
        }
    }
    spans
}

/// The paths among `spans`, in order: what the batch check is asked.
pub fn paths(spans: &[Span]) -> Vec<PathBuf> {
    let paths = spans.iter().filter_map(|(.., t)| match t {
        Target::Path(p, _) => Some(p.clone()),
        Target::Url(_) => None,
    });
    paths.collect()
}

/// The labels on `spans`: every URL, and each path whose answer in `exists` (one per path, in
/// order) is yes.
pub fn label(spans: Vec<Span>, exists: &[bool]) -> Hints {
    let mut answers = exists.iter();
    let kept: Vec<Span> = (spans.into_iter())
        .filter(|(.., t)| matches!(t, Target::Url(_)) || answers.next() == Some(&true))
        .collect();
    let labels = labels(kept.len());
    let items = kept
        .into_iter()
        .zip(labels)
        .map(|((row, c0, c1, target), label)| Hint {
            label,
            row,
            c0,
            c1,
            target,
        })
        .collect();
    Hints {
        items,
        typed: String::new(),
    }
}

/// Words of `text` that are URLs or (by `exists`) paths, as char ranges; a path may end in `:line[:col]`.
pub fn scan(text: &str, exists: impl Fn(&Path) -> bool) -> Vec<(usize, usize, Target)> {
    let chars: Vec<char> = text.chars().collect();
    let split = |c: char| c.is_whitespace() || "\"'`()<>[]{}|,;".contains(c);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if split(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !split(chars[i]) {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        let trimmed = word.trim_end_matches(['.', ':', '!', '?']);
        let end = start + trimmed.chars().count();
        if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
            out.push((start, end, Target::Url(trimmed.to_string())));
            continue;
        }
        let (path, line) = split_line(trimmed);
        let pathish = path.contains('/') || path.contains('.');
        if pathish && path != "." && path != ".." && exists(Path::new(path)) {
            let end = start + path.chars().count();
            out.push((start, end, Target::Path(PathBuf::from(path), line)));
        }
    }
    out
}

/// `src/a.rs:12:3` as `src/a.rs` and its line, 12 (none: the word names no line).
pub fn split_line(word: &str) -> (&str, Option<u32>) {
    let (mut w, mut line) = (word, None);
    for _ in 0..2 {
        let cut = w
            .rsplit_once(':')
            .and_then(|(head, n)| Some((head, n.parse::<u32>().ok()?)));
        match cut {
            Some((head, n)) => (w, line) = (head, Some(n).filter(|n| *n > 0)),
            None => break,
        }
    }
    (w, line)
}

/// `n` labels, all of one length: one letter while they fit, else two.
pub fn labels(n: usize) -> Vec<String> {
    let a: Vec<char> = ALPHABET.chars().collect();
    if n <= a.len() {
        return a.iter().take(n).map(|c| c.to_string()).collect();
    }
    let two = a
        .iter()
        .flat_map(|x| a.iter().map(move |y| format!("{x}{y}")));
    two.take(n).collect()
}

impl Hints {
    /// A typed letter (None: Backspace) narrows the labels; a whole label opens its target.
    pub fn key(&mut self, c: Option<char>) -> Step {
        match c {
            None if self.typed.pop().is_none() => return Step::Exit,
            None => return Step::Stay,
            Some(c) => self.typed.push(c.to_ascii_lowercase()),
        }
        if let Some(h) = self.items.iter().find(|h| h.label == self.typed) {
            return Step::Open(h.target.clone());
        }
        if self.items.iter().any(|h| h.label.starts_with(&self.typed)) {
            Step::Stay
        } else {
            Step::Exit
        }
    }
}

#[cfg(test)]
#[path = "hints_tests.rs"]
mod tests;
