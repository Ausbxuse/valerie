//! Keys to nvim (no gpui): a keystroke becomes `nvim_input` notation (`<C-w>`, `<M-x>`, `<S-Tab>`, `<F5>`), a paste, or plain text left to the input handler (so input methods work); typed text is escaped (`<` as `<lt>`).

use crate::term::keys::{Input, Key};

pub fn input(k: &Key) -> Input {
    let m = k.mods;
    let key = k.key.as_str();
    if key.is_empty() || is_modifier(key) {
        return Input::Ignore;
    }
    if (m.ctrl && m.shift && !m.alt && key == "v") || (m.shift && !m.ctrl && key == "insert") {
        return Input::Paste;
    }
    let printable = k
        .text
        .as_deref()
        .is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control));
    let chord = m.ctrl || m.alt || m.platform;
    if !chord && printable && (special(key).is_none() || key == "space") {
        return Input::Text;
    }
    let (base, shift) = match special(key) {
        Some(s) => (s.to_string(), m.shift),
        None => {
            let mut it = key.chars();
            let (Some(c), None) = (it.next(), it.next()) else {
                return Input::Ignore;
            };
            // a shifted letter is its capital; a shifted symbol is what it produced
            let shifted = k.text.clone().filter(|t| m.shift && t.chars().count() == 1);
            match shifted {
                Some(t) if !m.ctrl || !c.is_ascii_alphabetic() => (escape_one(&t), false),
                _ => (escape_one(&c.to_string()), m.shift),
            }
        }
    };
    let mut prefix = String::new();
    for (on, p) in [
        (m.ctrl, "C-"),
        (m.alt, "M-"),
        (shift, "S-"),
        (m.platform, "D-"),
    ] {
        if on {
            prefix.push_str(p);
        }
    }
    if prefix.is_empty() && base.len() == 1 {
        return Input::Send(base);
    }
    let base = base.trim_start_matches('<').trim_end_matches('>');
    Input::Send(format!("<{prefix}{base}>"))
}

/// Typed text as `nvim_input` keys: only `<` is special.
pub fn text(s: &str) -> String {
    s.replace('<', "<lt>")
}

fn escape_one(c: &str) -> String {
    match c {
        "<" => "<lt>".into(),
        "\\" => "<Bslash>".into(),
        "|" => "<Bar>".into(),
        _ => c.into(),
    }
}

fn is_modifier(key: &str) -> bool {
    let bare = [
        "shift", "control", "alt", "platform", "function", "capslock", "super", "meta", "hyper",
    ];
    bare.contains(&key)
        || ["shift_", "control_", "alt_", "super_"]
            .iter()
            .any(|p| key.starts_with(p))
}

fn special(key: &str) -> Option<&'static str> {
    const F: [&str; 12] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];
    Some(match key {
        "escape" => "Esc",
        "enter" => "CR",
        "tab" => "Tab",
        "backspace" => "BS",
        "delete" => "Del",
        "insert" => "Insert",
        "space" => "Space",
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        _ => return F.into_iter().find(|f| f.to_lowercase() == key),
    })
}

/// The editor's keys for the keys panel: paste is the app's (`input`), every other key is nvim's.
pub fn groups() -> Vec<crate::keys::local::Group> {
    let rows = vec![
        ("Ctrl-Shift-v Shift-Insert".into(), "Paste the clipboard"),
        ("ga".into(), "Send {motion} or the selection to the agent"),
        ("gA".into(), "Send it and open the agent's composer"),
        ("gx".into(), "Open the URL or file under the cursor"),
        ("Space f f".into(), "Files (the picker)"),
        ("Space f g".into(), "Grep (the picker)"),
        ("g?".into(), "This panel"),
        ("—".into(), "Every other key goes to nvim"),
    ];
    vec![("Editor", rows)]
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
