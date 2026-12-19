//! The keys after the prefix: the app's own table (iter-864's translated tmux defaults), the user's tmux config's bindings over it, and the keys panel's group of what they do.

use super::keymap::spell;
use super::keys::Key;
use super::prefix::{self, Bound, Config};
use crate::keys::local::{Group, Key as Row, cap, find, k};
use crate::shell::keymap::Action;

/// What the key after the prefix does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefix {
    Copy,
    Hints,
    /// The prefix key itself to the program.
    PassThrough,
    /// `:`: a tmux command typed for the terminal's server.
    Prompt,
    /// The last command and its output to the agent.
    SendLast,
    /// A window key, as iter-864: every terminal is its own column, so tmux's splits and
    /// pane keys are the strip's columns.
    Window(Action),
}

const PREFIX: &[Row<Prefix>] = &[
    k(&["["], Prefix::Copy, "Copy mode"),
    k(&["f"], Prefix::Hints, "Hints: open a link or path"),
    k(&[":"], Prefix::Prompt, "A tmux command"),
    k(&["?"], Prefix::Window(Action::KeysHelp), "These keys"),
    k(
        &["%", "\"", "c", "space"],
        Prefix::Window(Action::NewTerminal),
        "Split: another shell column, on the right",
    ),
    k(
        &[","],
        Prefix::Window(Action::RenameWindow),
        "Rename the window",
    ),
    k(
        &["x"],
        Prefix::Window(Action::Close),
        "Close this terminal's column",
    ),
    k(
        &["{"],
        Prefix::Window(Action::MoveLeft),
        "Move the column left",
    ),
    k(
        &["}"],
        Prefix::Window(Action::MoveRight),
        "Move the column right",
    ),
    k(
        &["left"],
        Prefix::Window(Action::FocusLeft),
        "The column on the left",
    ),
    k(
        &["right"],
        Prefix::Window(Action::FocusRight),
        "The column on the right",
    ),
    k(
        &[";"],
        Prefix::Window(Action::FocusPrevious),
        "The column focused before",
    ),
    k(
        &["z"],
        Prefix::Window(Action::Maximise),
        "The column the window wide, and back",
    ),
];

/// The prefix key's action (None: the prefix, then this key, go to tmux).
pub fn prefix(key: &Key) -> Option<Bound> {
    prefix_in(prefix::config(), key)
}

/// `prefix` under the config `c`: its bindings first, then the app's own table (a key it
/// unbinds does nothing here); a printable key by the character it typed (`%` is shift+5, `{`
/// shift+[), else by its name (`enter`, `ctrl+p`); the prefix again sends the prefix.
pub fn prefix_in(c: &Config, key: &Key) -> Option<Bound> {
    let m = key.mods;
    let typed = key
        .text
        .as_deref()
        .filter(|t| t.chars().count() == 1 && *t != " " && !m.ctrl && !m.alt && !m.platform);
    let bare = !m.ctrl && !m.alt && !m.platform;
    let named = || bare.then(|| key.key.clone()).or_else(|| spell(key));
    let spelled = typed.map(str::to_string).or_else(named)?;
    if spelled == c.key {
        return Some(Bound::Act(Prefix::PassThrough));
    }
    match c.lookup(&spelled) {
        Some(bound) => bound.cloned(),
        None => find(PREFIX, &spelled).map(Bound::Act),
    }
}

/// The panel's prefix group: the config's keys, then the app's own ones it leaves alone.
pub fn group(c: &'static Config) -> Group {
    let label = |b: &'static Bound, cmd: &'static str| match b {
        Bound::Act(p) => PREFIX.iter().find(|r| r.act == *p).map_or(cmd, |r| r.label),
        Bound::Tmux(_) => cmd,
    };
    let mut rows: Vec<(String, &'static str)> = c
        .binds
        .iter()
        .map(|(key, b, cmd)| (cap(key), label(b, cmd)))
        .collect();
    for r in PREFIX {
        let free: Vec<String> = r
            .keys
            .iter()
            .filter(|key| c.lookup(key).is_none())
            .map(|key| cap(key))
            .collect();
        if !free.is_empty() {
            rows.push((free.join(" "), r.label));
        }
    }
    rows.push(("Other".into(), "The prefix, then the key, go to tmux"));
    (c.title.as_str(), rows)
}
