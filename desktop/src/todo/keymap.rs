//! The todo column's keys: one table for the list, one for the history, and the panel's groups.

use crate::keys::local::{Group, Key, group, k};

/// What a key does to the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Next,
    Prev,
    Last,
    First,
    Remove,
    Toggle,
    Below,
    Edit,
    Undo,
    History,
}

/// The list's keys; shifted keys are spelled upper case (`G`: shift+g).
pub const LIST: &[Key<Act>] = &[
    k(&["j", "down"], Act::Next, "Next"),
    k(&["k", "up"], Act::Prev, "Previous"),
    k(&["G"], Act::Last, "Last"),
    k(&["x", "space"], Act::Toggle, "Done / not done"),
    k(&["o"], Act::Below, "New todo below"),
    k(&["i", "a", "enter"], Act::Edit, "Edit the words"),
    k(&["u"], Act::Undo, "Undo"),
    k(&["H"], Act::History, "History"),
];

/// The two-key sequences, kept apart from `LIST` so a named key (`up`) never reads as one.
pub const SEQS: &[Key<Act>] = &[
    k(&["gg"], Act::First, "First"),
    k(&["dd"], Act::Remove, "Remove"),
];

/// What a key does in the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Past {
    Older,
    Newer,
    Restore,
    Leave,
}

pub const HISTORY: &[Key<Past>] = &[
    k(&["j", "down"], Past::Older, "Older"),
    k(&["k", "up"], Past::Newer, "Newer"),
    k(&["enter"], Past::Restore, "Restore this version"),
    k(&["escape", "q", "h"], Past::Leave, "Back to the list"),
];

/// The key's spelling in the tables: shift held, upper case (`h` → `H`); an upper-case name
/// typed without shift is no key.
pub fn spelled(key: &str, shift: bool) -> Option<String> {
    match shift {
        true => Some(key.to_uppercase()),
        false if key.chars().any(char::is_uppercase) => None,
        false => Some(key.to_string()),
    }
}

/// The todo column's keys, as the keys panel lists them.
pub fn groups() -> Vec<Group> {
    let mut list = group("Todos", LIST);
    list.1.extend(group("", SEQS).1);
    vec![list, group("History", HISTORY)]
}
