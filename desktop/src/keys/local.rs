//! A view's own key table (key → action → the panel's words): the feature's handler dispatches
//! from it and the keys panel lists it, so the two can't drift.

use super::bind;

/// One row: the keys that do `act`, spelled as the handler matches them (`"j"`, `"down"`,
/// `"ctrl+d"`, a two-key sequence `"gg"`), and what the panel says it does.
pub struct Key<A: 'static> {
    pub keys: &'static [&'static str],
    pub act: A,
    pub label: &'static str,
}

/// A row, for short tables.
pub const fn k<A>(keys: &'static [&'static str], act: A, label: &'static str) -> Key<A> {
    Key { keys, act, label }
}

/// One titled group of a view's keys, as the panel shows it: (keycaps, what it does).
pub type Group = (&'static str, Vec<(String, &'static str)>);

/// The action `key` does in `table` (the first row that lists it).
pub fn find<A: Clone>(table: &[Key<A>], key: &str) -> Option<A> {
    let row = table.iter().find(|r| r.keys.contains(&key));
    row.map(|r| r.act.clone())
}

/// Whether `key` begins a two-key sequence of `table` (the `g` of `gg`).
pub fn starts<A>(table: &[Key<A>], key: &str) -> bool {
    let named = |s: &str| s == "up" || (s.starts_with('f') && s[1..].parse::<u8>().is_ok());
    let seq = |s: &&str| s.len() == 2 && !s.contains('+') && !named(s) && s.starts_with(key);
    key.len() == 1 && table.iter().any(|r| r.keys.iter().any(seq))
}

/// `table` titled `title`, as the panel lists it.
pub fn group<A>(title: &'static str, table: &[Key<A>]) -> Group {
    let caps = |r: &Key<A>| r.keys.iter().map(|k| cap(k)).collect::<Vec<_>>().join(" ");
    (title, table.iter().map(|r| (caps(r), r.label)).collect())
}

/// A key as a keycap: `ctrl+d` → `Ctrl-d`, `pagedown` → `PageDown`, `gg` → `gg`.
pub fn cap(key: &str) -> String {
    if key.len() > 1 && key.contains(' ') {
        return key.split(' ').map(cap).collect::<Vec<_>>().join(" ");
    }
    let named = match key {
        "escape" => "Esc",
        "enter" => "Enter",
        "pagedown" => "PageDown",
        "pageup" => "PageUp",
        "space" => "Space",
        "backspace" => "Backspace",
        "tab" => "Tab",
        "delete" => "Delete",
        "home" => "Home",
        "end" => "End",
        "up" => "↑",
        "down" => "↓",
        "left" => "←",
        "right" => "→",
        _ if key.len() > 1 && key.contains('+') => {
            return bind::parse(key).map_or_else(|| key.into(), |b| bind::label(&b));
        }
        _ => key,
    };
    named.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &[Key<u8>] = &[
        k(&["j", "down"], 1, "Down"),
        k(&["up"], 4, "Up"),
        k(&["gg"], 2, "Top"),
        k(&["ctrl+d"], 3, "Half"),
    ];

    #[test]
    fn finds_sequences_and_caps() {
        assert_eq!(find(T, "down"), Some(1));
        assert_eq!(find(T, "gg"), Some(2));
        assert_eq!(find(T, "x"), None);
        assert!(starts(T, "g") && !starts(T, "j") && !starts(T, "u"));
        let g = group("Moves", T);
        assert_eq!(g.1[0].0, "j ↓");
        assert_eq!(g.1[3].0, "Ctrl-d");
    }
}
