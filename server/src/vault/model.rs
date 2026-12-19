//! A change to Home.md made on its lines (pure): where the change's line is now, the lines
//! after it, what undoes it, and what happened, for Home.times and the trash.

use valerie_proto::vault::{At, Place, TodoOp};

use super::words;

/// The change made, as the edge files it.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Added(String),
    /// A line made another: reworded, replaced, ticked or unticked.
    Edited {
        was: String,
        now: String,
    },
    Removed(String),
    Moved,
    /// Nothing to do (the box was already so, the words already those).
    None,
}

#[derive(Debug, PartialEq)]
pub struct Applied {
    pub lines: Vec<String>,
    pub undo: TodoOp,
    pub change: Change,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// No line says what the client saw: someone changed it meanwhile.
    Gone,
    NotATask,
    NotAListItem,
    Empty,
    /// A line can't hold a line break.
    Multiline,
}

/// Where the line the client saw is now: at its place if it still says the same, else the
/// nearest line that does.
pub fn find(lines: &[String], at: &At) -> Option<usize> {
    if lines.get(at.line) == Some(&at.raw) {
        return Some(at.line);
    }
    let same = lines.iter().enumerate().filter(|(_, l)| **l == at.raw);
    same.min_by_key(|(i, _)| i.abs_diff(at.line))
        .map(|(i, _)| i)
}

/// The index a line put at `place` gets.
fn slot(lines: &[String], place: &Place) -> Result<usize, Refused> {
    match place {
        Place::Top => Ok(0),
        Place::End => Ok(lines
            .iter()
            .rposition(|l| !l.trim().is_empty())
            .map_or(0, |p| p + 1)),
        Place::After(at) => find(lines, at).map(|i| i + 1).ok_or(Refused::Gone),
    }
}

/// The place that puts a line back at index `i` of `lines`.
fn place_of(lines: &[String], i: usize) -> Place {
    match i.checked_sub(1) {
        None => Place::Top,
        Some(p) => Place::After(here(lines, p)),
    }
}

fn here(lines: &[String], i: usize) -> At {
    At {
        line: i,
        raw: lines[i].clone(),
    }
}

/// `op` made on `lines`.
pub fn apply(lines: &[String], op: &TodoOp) -> Result<Applied, Refused> {
    let mut lines = lines.to_vec();
    let (undo, change) = match op {
        TodoOp::Add { place, raw } => add(&mut lines, place, raw)?,
        TodoOp::Reword { at, words } => {
            let i = find(&lines, at).ok_or(Refused::Gone)?;
            let words = one_line(words)?;
            if words.trim().is_empty() {
                return Err(Refused::Empty);
            }
            let now = words::reword(&lines[i], words).ok_or(Refused::NotAListItem)?;
            replace(&mut lines, i, now)
        }
        TodoOp::Replace { at, raw } => {
            let i = find(&lines, at).ok_or(Refused::Gone)?;
            replace(&mut lines, i, one_line(raw)?.to_string())
        }
        TodoOp::Toggle { at, done } => {
            let i = find(&lines, at).ok_or(Refused::Gone)?;
            let was = words::task(&lines[i]).ok_or(Refused::NotATask)?;
            let now = match was == *done {
                true => lines[i].clone(),
                false => words::set_done(&lines[i], *done),
            };
            replace(&mut lines, i, now)
        }
        TodoOp::Remove { at } => {
            let i = find(&lines, at).ok_or(Refused::Gone)?;
            let gone = lines.remove(i);
            let place = place_of(&lines, i);
            let undo = TodoOp::Add {
                place,
                raw: gone.clone(),
            };
            (undo, Change::Removed(gone))
        }
        TodoOp::Move { at, place } => move_to(&mut lines, at, place)?,
    };
    Ok(Applied {
        lines,
        undo,
        change,
    })
}

fn add(lines: &mut Vec<String>, place: &Place, raw: &str) -> Result<(TodoOp, Change), Refused> {
    let raw = one_line(raw)?;
    if raw.trim().is_empty() {
        return Err(Refused::Empty);
    }
    let i = slot(lines, place)?;
    lines.insert(i, raw.to_string());
    let undo = TodoOp::Remove { at: here(lines, i) };
    Ok((undo, Change::Added(raw.into())))
}

fn move_to(lines: &mut Vec<String>, at: &At, place: &Place) -> Result<(TodoOp, Change), Refused> {
    let i = find(lines, at).ok_or(Refused::Gone)?;
    let line = lines.remove(i);
    let back = place_of(lines, i);
    let j = match slot(lines, place) {
        Ok(j) => j,
        Err(e) => {
            lines.insert(i, line);
            return Err(e);
        }
    };
    lines.insert(j, line);
    let undo = TodoOp::Move {
        at: here(lines, j),
        place: back,
    };
    Ok((undo, if i == j { Change::None } else { Change::Moved }))
}

/// Line `i` made `now`; the change that puts it back.
fn replace(lines: &mut [String], i: usize, now: String) -> (TodoOp, Change) {
    let was = std::mem::replace(&mut lines[i], now.clone());
    let undo = TodoOp::Replace {
        at: here(lines, i),
        raw: was.clone(),
    };
    let change = if was == now {
        Change::None
    } else {
        Change::Edited { was, now }
    };
    (undo, change)
}

fn one_line(s: &str) -> Result<&str, Refused> {
    if s.contains(['\n', '\r']) {
        Err(Refused::Multiline)
    } else {
        Ok(s)
    }
}

/// Splits file text into lines as the phone does: `\r\n` read as `\n`, no last empty line.
pub fn split(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .replace("\r\n", "\n")
        .split('\n')
        .map(Into::into)
        .collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

/// The file text of `lines`.
pub fn join(lines: &[String]) -> String {
    if lines.is_empty() {
        String::new()
    } else {
        lines.join("\n") + "\n"
    }
}
