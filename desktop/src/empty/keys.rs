//! The empty window's keys: what each key asks of the recent-files list (`n` rows, `sel` chosen).
//! A table without gpui; the shell carries it out.

use crate::keys::local::{Group, Key, find, group, k};

/// The most rows shown (`1`…`9` open them).
pub const MAX_ROWS: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Down,
    Up,
    Open,
    Find,
    Files,
}

const KEYS: &[Key<Act>] = &[
    k(&["j", "down"], Act::Down, "Next file"),
    k(&["k", "up"], Act::Up, "Previous file"),
    k(&["enter"], Act::Open, "Open the file"),
    k(&["/"], Act::Find, "Find a file"),
    k(&["-"], Act::Files, "The files pane"),
];

/// What a key does to the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Select(usize),
    Open(usize),
    Find,
    Files,
}

/// `key` (a named key or the typed character) on `n` rows with `sel` chosen; `None`: not ours.
pub fn key(key: &str, sel: usize, n: usize) -> Option<Out> {
    if let Some(i) = digit(key) {
        return (i < n).then_some(Out::Open(i));
    }
    let last = n.checked_sub(1);
    match find(KEYS, key)? {
        Act::Find => Some(Out::Find),
        Act::Files => Some(Out::Files),
        Act::Down => last.map(|l| Out::Select((sel + 1).min(l))),
        Act::Up => last.map(|_| Out::Select(sel.saturating_sub(1))),
        Act::Open => last.map(|l| Out::Open(sel.min(l))),
    }
}

/// `1`…`9` as a row's index.
fn digit(key: &str) -> Option<usize> {
    let b = key.as_bytes();
    (b.len() == 1 && (b'1'..=b'9').contains(&b[0])).then(|| usize::from(b[0] - b'1'))
}

/// The keys panel's group for the empty window.
pub fn groups() -> Vec<Group> {
    let mut g = group("Recent files", KEYS);
    g.1.push(("1–9".into(), "Open that file"));
    vec![g]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_choose_and_open_rows() {
        let cases = [
            ("j", 0, 3, Some(Out::Select(1))),
            ("down", 2, 3, Some(Out::Select(2))),
            ("k", 0, 3, Some(Out::Select(0))),
            ("up", 2, 3, Some(Out::Select(1))),
            ("enter", 1, 3, Some(Out::Open(1))),
            ("enter", 5, 3, Some(Out::Open(2))),
            ("3", 0, 3, Some(Out::Open(2))),
            ("4", 0, 3, None),
            ("0", 0, 3, None),
            ("/", 0, 0, Some(Out::Find)),
            ("-", 0, 0, Some(Out::Files)),
            ("j", 0, 0, None),
            ("enter", 0, 0, None),
            ("x", 0, 3, None),
        ];
        for (k, sel, n, want) in cases {
            assert_eq!(key(k, sel, n), want, "{k} on {n} rows at {sel}");
        }
    }
}
