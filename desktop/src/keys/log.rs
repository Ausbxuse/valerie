//! The key log the user turns on with `VALERIE_LOG_KEYS=1`: every key reaching the window and
//! who took it (the shell's chord, a column, the input method), appended to
//! `~/.cache/valerie-keys.log`.

use std::io::Write;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{App, Keystroke};

/// Whether the log is on (read once, at the first key).
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VALERIE_LOG_KEYS").is_ok_and(|v| v == "1"))
}

/// Appends one line, built only when the log is on.
pub fn note(what: impl FnOnce() -> String) {
    if !on() {
        return;
    }
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let path = std::path::Path::new(&home).join(".cache/valerie-keys.log");
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{}", line(ms, &what()));
    }
}

/// Logs every key down reaching the window, before anything handles it, and what holds focus.
pub fn watch(cx: &mut App) {
    if !on() {
        return;
    }
    note(|| "log on".into());
    cx.intercept_keystrokes(|e, window, cx| {
        let focused = window.focused(cx).is_some();
        note(|| format!("key {} (focus held: {focused})", stroke(&e.keystroke)));
    })
    .detach();
}

/// A keystroke as the log writes it: modifiers, key, and the character it types.
pub fn stroke(k: &Keystroke) -> String {
    let m = &k.modifiers;
    let mods = [
        (m.control, "ctrl-"),
        (m.alt, "alt-"),
        (m.shift, "shift-"),
        (m.platform, "super-"),
    ];
    let mut out: String = mods.iter().filter(|(on, _)| *on).map(|(_, s)| *s).collect();
    out.push_str(&k.key);
    if let Some(c) = &k.key_char {
        out.push_str(&format!(" {c:?}"));
    }
    out
}

fn line(ms: u128, what: &str) -> String {
    format!("{}.{:03} {what}", ms / 1000, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_and_lines() {
        let cases = [
            ("alt-j", "alt-j"),
            ("ctrl-alt-shift-x", "ctrl-alt-shift-x"),
            ("a", "a"),
        ];
        for (input, want) in cases {
            let mut k = Keystroke::parse(input).unwrap();
            k.key_char = None;
            assert_eq!(stroke(&k), want);
        }
        let mut k = Keystroke::parse("a").unwrap();
        k.key_char = Some("a".into());
        assert_eq!(stroke(&k), "a \"a\"");
        assert_eq!(
            line(1_700_000_000_042, "key alt-j"),
            "1700000000.042 key alt-j"
        );
    }
}
