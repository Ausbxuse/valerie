//! Keys to tmux (no gpui): a keystroke becomes a tmux key name (`C-c`, `M-x`, `BTab`, `F5`), text for the input handler, or a paste; each becomes the `send-keys` lines for the client's pane. Special keys go by name, so tmux encodes them in the mode the program asked for (application cursor keys, extended keys).

use std::fmt::Write;

use super::control::quote;

/// Bytes per `send-keys -H` line, so no command line grows past tmux's limits.
const HEX_CHUNK: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
}

/// One keystroke as gpui names it (`a`, `enter`, `f5`, `shift`) and the text it produced.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Key {
    pub key: String,
    pub mods: Mods,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// What a keystroke is to a grid column (terminal or editor).
pub enum Input {
    /// The key in the target's notation: a tmux `send-keys` line, or `nvim_input` keys.
    Send(String),
    /// Printable text: the input handler delivers it (so input methods work).
    Text,
    /// Paste the clipboard (Ctrl-Shift-V, Shift-Insert).
    Paste,
    /// A bare modifier, or a key the target has no name for.
    Ignore,
}

pub fn input(k: &Key) -> Input {
    let m = k.mods;
    let key = k.key.as_str();
    if key.is_empty() || is_modifier(key) {
        return Input::Ignore;
    }
    let paste_v = m.ctrl && m.shift && !m.alt && key == "v";
    if paste_v || (m.shift && !m.ctrl && !m.alt && key == "insert") {
        return Input::Paste;
    }
    let chord = m.ctrl || m.alt;
    let printable = k
        .text
        .as_deref()
        .is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control));
    if !chord && !m.platform && printable && (special(key).is_none() || key == "space") {
        return Input::Text;
    }
    if key == "tab" && m.shift && !chord {
        return Input::Send(send_key("BTab"));
    }
    let Some((base, shift)) = base_name(k) else {
        return Input::Ignore;
    };
    let mut name = String::new();
    for (on, prefix) in [(m.ctrl, "C-"), (m.alt, "M-"), (shift, "S-")] {
        if on {
            name.push_str(prefix);
        }
    }
    name.push_str(&base);
    Input::Send(send_key(&name))
}

fn send_key(name: &str) -> String {
    format!("send-keys {}", quote(name))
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

/// Typed text: literal (`-l`) when printable; as bytes when it holds a control character,
/// since a newline would end the command line.
pub fn text_lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    if text.chars().any(char::is_control) {
        return hex_lines(text.as_bytes());
    }
    vec![format!("send-keys -l -- {}", quote(text))]
}

/// Clipboard text as typed: newlines become CR (what Enter sends), wrapped in bracketed-paste
/// markers when the program asked, markers inside removed so a paste can't end itself early.
pub fn paste_lines(text: &str, bracketed: bool) -> Vec<String> {
    let body = text.replace("\r\n", "\r").replace('\n', "\r");
    if !bracketed {
        return hex_lines(body.as_bytes());
    }
    let body = body.replace("\x1b[201~", "").replace("\x1b[200~", "");
    hex_lines(&[b"\x1b[200~", body.as_bytes(), b"\x1b[201~"].concat())
}

/// `n` wheel notches (up: older lines) at a view cell, for a program that asked for mouse
/// reports: SGR when it asked for that, else the legacy X10 bytes; at most 10 notches a line.
pub fn wheel_report(up: bool, n: usize, (col, row): (usize, usize), sgr: bool) -> Vec<String> {
    let button = if up { 64u8 } else { 65 };
    let one = if sgr {
        format!("\x1b[<{button};{};{}M", col + 1, row + 1).into_bytes()
    } else {
        let enc = |v: usize| 33 + v.min(222) as u8;
        vec![0x1b, b'[', b'M', 32 + button, enc(col), enc(row)]
    };
    hex_lines(&one.repeat(n.min(10)))
}

/// `send-keys -H 1b 5b 41`, one line per 512 bytes.
pub fn hex_lines(bytes: &[u8]) -> Vec<String> {
    bytes
        .chunks(HEX_CHUNK)
        .map(|chunk| {
            let mut line = String::from("send-keys -H");
            for b in chunk {
                let _ = write!(line, " {b:02x}");
            }
            line
        })
        .collect()
}

/// The name after the modifiers, and whether `S-` is still wanted.
fn base_name(k: &Key) -> Option<(String, bool)> {
    let shift = k.mods.shift;
    if let Some(s) = special(&k.key) {
        return Some((s.to_string(), shift));
    }
    let mut it = k.key.chars();
    let c = it.next()?;
    if it.next().is_some() {
        return None;
    }
    if shift && c.is_ascii_alphabetic() {
        // M-X rather than M-S-x; Ctrl-Shift-letter is the same byte as Ctrl-letter.
        let c = if k.mods.ctrl {
            c
        } else {
            c.to_ascii_uppercase()
        };
        return Some((c.to_string(), false));
    }
    if shift && !c.is_ascii_alphanumeric() {
        let produced = k.text.clone().filter(|s| s.chars().count() == 1);
        return Some((produced.unwrap_or_else(|| c.to_string()), false));
    }
    Some((c.to_string(), shift))
}

fn special(key: &str) -> Option<&'static str> {
    const F: [&str; 12] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];
    Some(match key {
        "escape" => "Escape",
        "enter" => "Enter",
        "tab" => "Tab",
        "backspace" => "BSpace",
        "delete" => "DC",
        "insert" => "IC",
        "space" => "Space",
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PPage",
        "pagedown" => "NPage",
        _ => return F.into_iter().find(|f| f.to_lowercase() == key),
    })
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
