//! Tests of `keys`: keystrokes to nvim notation, text, paste.

use super::{Input, input, text};
use crate::term::keys::{Key, Mods};

fn key(name: &str, mods: &str, typed: Option<&str>) -> Key {
    Key {
        key: name.into(),
        mods: Mods {
            ctrl: mods.contains('c'),
            alt: mods.contains('a'),
            shift: mods.contains('s'),
            platform: mods.contains('p'),
        },
        text: typed.map(Into::into),
    }
}

#[test]
fn keystrokes_to_notation() {
    let send = |s: &str| Input::Send(s.into());
    let cases = [
        (key("a", "", Some("a")), Input::Text),
        (key("a", "s", Some("A")), Input::Text),
        (key("space", "", Some(" ")), Input::Text),
        (key("escape", "", None), send("<Esc>")),
        (key("enter", "", Some("\r")), send("<CR>")),
        (key("enter", "s", None), send("<S-CR>")),
        (key("backspace", "", None), send("<BS>")),
        (key("tab", "s", None), send("<S-Tab>")),
        (key("w", "c", None), send("<C-w>")),
        (key("a", "cs", None), send("<C-S-a>")),
        (key("x", "a", Some("x")), send("<M-x>")),
        (key("x", "as", Some("X")), send("<M-X>")),
        (key(",", "c", None), send("<C-,>")),
        (key(",", "a", Some(",")), send("<M-,>")),
        (key("\\", "c", None), send("<C-Bslash>")),
        (key("pagedown", "", None), send("<PageDown>")),
        (key("up", "c", None), send("<C-Up>")),
        (key("f5", "", None), send("<F5>")),
        (key("s", "p", Some("s")), send("<D-s>")),
        (key("v", "cs", None), Input::Paste),
        (key("insert", "s", None), Input::Paste),
        (key("shift", "s", None), Input::Ignore),
        (key("control_l", "c", None), Input::Ignore),
    ];
    for (k, want) in cases {
        assert_eq!(input(&k), want, "{k:?}");
    }
}

#[test]
fn typed_text_escapes_lt() {
    for (typed, want) in [
        ("abc", "abc"),
        ("a<b", "a<lt>b"),
        ("<Esc>", "<lt>Esc>"),
        ("漢字", "漢字"),
    ] {
        assert_eq!(text(typed), want);
    }
}
