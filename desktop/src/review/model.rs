//! What the review column shows: the agent's last turn with edits, cut into its files (in the
//! order first edited) and their hunks (each edit's diff as the thread's step carries it, cut at
//! its gaps), and the rows a cursor walks.

use valerie_proto::{Change, Diff, DiffLine, Message, Role};

/// A file the turn edited (as the agent named it) and its hunks, in the order made.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: String,
    pub hunks: Vec<Diff>,
}

impl File {
    /// Lines added and removed over all its hunks.
    pub fn counts(&self) -> (u32, u32) {
        let add = self.hunks.iter().map(|d| d.added).sum();
        (add, self.hunks.iter().map(|d| d.removed).sum())
    }
}

/// One row of the column, all one line high: a file's line, a hunk's header, one of its lines,
/// the blank row between two files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    File(usize),
    Hunk(usize, usize),
    Line(usize, usize, usize),
    Gap,
}

/// An edit's hunks: its diff cut at the gaps. The counts of a diff too long to carry whole stay
/// whole, on its last hunk.
pub fn hunks(d: &Diff) -> Vec<Diff> {
    let count = |l: &[DiffLine], c| l.iter().filter(|l| l.change == c).count() as u32;
    let pieces = d.lines.split(|l| l.change == Change::Gap);
    let mut out: Vec<Diff> = pieces
        .filter(|p| p.iter().any(|l| l.change != Change::Same))
        .map(|p| Diff {
            added: count(p, Change::Added),
            removed: count(p, Change::Removed),
            lines: p.to_vec(),
        })
        .collect();
    let seen = |f: fn(&Diff) -> u32| out.iter().map(f).sum::<u32>();
    let (added, removed) = (seen(|h| h.added), seen(|h| h.removed));
    if let Some(last) = out.last_mut() {
        last.added += d.added.saturating_sub(added);
        last.removed += d.removed.saturating_sub(removed);
    }
    out
}

/// How many lines of the new file `h` has before its line `i`.
pub fn new_before(h: &Diff, i: usize) -> u32 {
    let new = h.lines[..i].iter().filter(|l| l.change != Change::Removed);
    new.count() as u32
}

/// `h`'s first added or removed line.
pub fn first_change(h: &Diff) -> usize {
    let same = h.lines.iter().take_while(|l| l.change == Change::Same);
    same.count()
}

/// `h`'s header as git writes it, its new text starting on line `start` of the file.
pub fn header(h: &Diff, start: u32) -> String {
    let side = |gone| h.lines.iter().filter(|l| l.change != gone).count();
    let (old, new) = (side(Change::Added), side(Change::Removed));
    let at = |n: usize| if n == 0 { 0 } else { start };
    format!("@@ -{},{old} +{},{new} @@", at(old), at(new))
}

/// `h` as the agent reads it: its header and its lines with their signs.
pub fn text(h: &Diff, start: u32) -> String {
    let sign = |l: &DiffLine| match l.change {
        Change::Added => '+',
        Change::Removed => '-',
        _ => ' ',
    };
    let lines = h.lines.iter().map(|l| format!("\n{}{}", sign(l), l.text));
    header(h, start) + &lines.collect::<String>()
}

/// The files of the last turn (from one prompt of the user's to the next) that edited any.
pub fn last_turn(messages: &[Message]) -> Vec<File> {
    let turns = messages.split(|m| m.role == Role::User);
    turns
        .rev()
        .map(files)
        .find(|f| !f.is_empty())
        .unwrap_or_default()
}

/// The files `messages` edit.
fn files(messages: &[Message]) -> Vec<File> {
    let mut out: Vec<File> = Vec::new();
    for m in messages {
        let Some(diff) = m.tool.as_ref().and_then(|t| t.diff.as_ref()) else {
            continue;
        };
        let cut = hunks(diff);
        match out.iter_mut().find(|f| f.path == m.text) {
            _ if cut.is_empty() => {}
            Some(f) => f.hunks.extend(cut),
            None => out.push(File {
                path: m.text.clone(),
                hunks: cut,
            }),
        }
    }
    out
}

/// The column's rows: each file's line, then its hunks, each its header and its lines.
pub fn rows(files: &[File]) -> Vec<Row> {
    let mut out = Vec::new();
    for (f, file) in files.iter().enumerate() {
        if f > 0 {
            out.push(Row::Gap);
        }
        out.push(Row::File(f));
        for (h, hunk) in file.hunks.iter().enumerate() {
            out.push(Row::Hunk(f, h));
            out.extend((0..hunk.lines.len()).map(|l| Row::Line(f, h, l)));
        }
    }
    out
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
