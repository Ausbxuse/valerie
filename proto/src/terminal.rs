//! An agent's own terminal for the phone, as the old agent hub served it: its pane drawn with
//! its colours (`GET /agents/{pid}/terminal`) and typing into it (`POST /agents/{pid}/keys`).

use serde::{Deserialize, Serialize};

/// `GET /agents/{pid}/terminal`: the pane's last lines with their colours (tmux's escapes) and
/// its size.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Terminal {
    pub ansi: String,
    pub cols: u16,
    pub rows: u16,
}

/// `POST /agents/{pid}/keys`: typed in order; every one is checked before any is typed.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Keys {
    pub keys: Vec<Key>,
}

/// Text typed as it is, or a key by tmux's name (see [`named`]).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    Text(String),
    Key(String),
}

/// At most this many keys in one request, and this much text in one.
pub const KEYS_MAX: usize = 200;
pub const TEXT_MAX: usize = 4000;

/// Keys the phone may press, as the old hub allowed them: Enter, Escape, Tab, the arrows and the
/// like, F1–F12, any of them with Ctrl, Alt or both (C-, M-, C-M-), and a character with one.
pub fn named(key: &str) -> bool {
    let (bare, modified) = match ["C-M-", "C-", "M-"]
        .iter()
        .find_map(|m| key.strip_prefix(m))
    {
        Some(rest) => (rest, true),
        None => (key, false),
    };
    const NAMES: [&str; 16] = [
        "Enter", "Escape", "Tab", "BTab", "BSpace", "DC", "IC", "Up", "Down", "Left", "Right",
        "Home", "End", "PPage", "NPage", "Space",
    ];
    let function = |s: &str| {
        let digits = s
            .strip_prefix('F')
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()));
        let n = digits
            .filter(|n| !n.starts_with('0'))
            .and_then(|n| n.parse::<u8>().ok());
        n.is_some_and(|n| (1..=12).contains(&n))
    };
    let char_key = |s: &str| {
        let mut c = s.chars();
        matches!((c.next(), c.next()), (Some(ch), None) if ch.is_ascii_lowercase()
            || ch.is_ascii_digit() || "@[]\\^_".contains(ch))
    };
    NAMES.contains(&bare) || function(bare) || modified && char_key(bare)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_the_old_hubs() {
        for ok in [
            "Enter", "C-c", "C-M-Up", "C-Home", "M-Escape", "F1", "F9", "F12", "M-x",
        ] {
            assert!(named(ok), "{ok}");
        }
        for no in [
            "",
            "C-",
            "Enter Enter",
            "rm -rf",
            "C-Foo",
            "Up;",
            "C-A",
            "c",
            "F13",
            "F0",
            "F01",
            "Fa",
            "F+1",
        ] {
            assert!(!named(no), "{no}");
        }
    }

    #[test]
    fn a_key_is_text_or_a_name_on_the_wire() {
        let keys: Keys =
            serde_json::from_str(r#"{"keys":[{"text":"ls"},{"key":"Enter"}]}"#).unwrap();
        assert_eq!(
            keys.keys,
            [Key::Text("ls".into()), Key::Key("Enter".into())]
        );
    }
}
