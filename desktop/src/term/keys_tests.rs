//! Tests of `keys`: tmux names for keys and chords, text and paste lines.

use super::{Input, Key, Mods, input, paste_lines, text_lines, wheel_report};

/// `ctrl-alt-shift-platform-` prefixes then the key, as gpui spells keystrokes.
fn ks(spec: &str, text: Option<&str>) -> Key {
    let mut mods = Mods::default();
    let mut rest = spec;
    while let Some((flag, tail)) = rest.split_once('-').filter(|(_, t)| !t.is_empty()) {
        match flag {
            "ctrl" => mods.ctrl = true,
            "alt" => mods.alt = true,
            "shift" => mods.shift = true,
            "platform" => mods.platform = true,
            _ => break,
        }
        rest = tail;
    }
    Key {
        key: rest.into(),
        mods,
        text: text.map(String::from),
    }
}

fn send(name: &str) -> Input {
    Input::Send(format!("send-keys '{name}'"))
}

#[test]
fn keys_and_chords_by_tmux_name() {
    let table = [
        ("enter", "Enter"),
        ("backspace", "BSpace"),
        ("tab", "Tab"),
        ("shift-tab", "BTab"),
        ("ctrl-shift-tab", "C-S-Tab"),
        ("escape", "Escape"),
        ("up", "Up"),
        ("down", "Down"),
        ("left", "Left"),
        ("right", "Right"),
        ("ctrl-left", "C-Left"),
        ("shift-up", "S-Up"),
        ("alt-right", "M-Right"),
        ("home", "Home"),
        ("end", "End"),
        ("pageup", "PPage"),
        ("pagedown", "NPage"),
        ("insert", "IC"),
        ("delete", "DC"),
        ("f1", "F1"),
        ("f12", "F12"),
        ("ctrl-f5", "C-F5"),
        ("ctrl-c", "C-c"),
        ("ctrl-d", "C-d"),
        ("ctrl-shift-a", "C-a"),
        ("ctrl-[", "C-["),
        ("ctrl-space", "C-Space"),
        ("alt-x", "M-x"),
        ("alt-shift-x", "M-X"),
        ("ctrl-alt-x", "C-M-x"),
        ("alt-backspace", "M-BSpace"),
        ("alt-enter", "M-Enter"),
        ("shift-enter", "S-Enter"),
        ("alt-1", "M-1"),
        ("platform-k", "k"),
    ];
    for (spec, name) in table {
        assert_eq!(input(&ks(spec, None)), send(name), "{spec}");
    }
    assert_eq!(
        input(&ks("ctrl-\\", None)),
        Input::Send(r"send-keys 'C-\'".into())
    );
}

#[test]
fn text_paste_and_bare_modifiers() {
    let table = [
        ("alt-shift-,", Some("<"), send("M-<")),
        ("alt-shift-,", None, send("M-,")),
        ("a", Some("a"), Input::Text),
        ("shift-a", Some("A"), Input::Text),
        ("space", Some(" "), Input::Text),
        ("é", Some("é"), Input::Text),
        ("shift-1", Some("!"), Input::Text),
        ("platform-a", Some("a"), send("a")),
        ("enter", Some("\r"), send("Enter")),
        ("ctrl-shift-v", None, Input::Paste),
        ("shift-insert", None, Input::Paste),
        ("ctrl-alt-shift-v", None, send("C-M-v")),
        ("shift", None, Input::Ignore),
        ("control", None, Input::Ignore),
        ("shift_l", None, Input::Ignore),
        ("", None, Input::Ignore),
        ("f13", None, Input::Ignore),
        ("menu", None, Input::Ignore),
    ];
    for (spec, text, want) in table {
        assert_eq!(input(&ks(spec, text)), want, "{spec} {text:?}");
    }
}

#[test]
fn text_lines_table() {
    let table: [(&str, &[&str]); 4] = [
        ("", &[]),
        ("ls", &["send-keys -l -- 'ls'"]),
        ("it's", &["send-keys -l -- 'it'\"'\"'s'"]),
        ("a\tb", &["send-keys -H 61 09 62"]),
    ];
    for (text, want) in table {
        assert_eq!(text_lines(text), want, "{text:?}");
    }
}

#[test]
fn paste_lines_table() {
    let table: [(&str, bool, &str); 4] = [
        ("a\nb", false, "send-keys -H 61 0d 62"),
        ("a\r\nb", false, "send-keys -H 61 0d 62"),
        (
            "x",
            true,
            "send-keys -H 1b 5b 32 30 30 7e 78 1b 5b 32 30 31 7e",
        ),
        (
            "\x1b[201~x",
            true,
            "send-keys -H 1b 5b 32 30 30 7e 78 1b 5b 32 30 31 7e",
        ),
    ];
    for (text, bracketed, want) in table {
        assert_eq!(paste_lines(text, bracketed), [want], "{text:?}");
    }
    let long = paste_lines(&"y".repeat(1025), false);
    assert_eq!(long.len(), 3);
    assert_eq!(long[0].matches(" ").count(), 1 + 512);
}

#[test]
fn wheel_reports_sgr_or_x10() {
    let table = [
        (
            true,
            1,
            (0, 0),
            true,
            "send-keys -H 1b 5b 3c 36 34 3b 31 3b 31 4d",
        ),
        (
            false,
            1,
            (9, 4),
            true,
            "send-keys -H 1b 5b 3c 36 35 3b 31 30 3b 35 4d",
        ),
        (true, 1, (0, 0), false, "send-keys -H 1b 5b 4d 60 21 21"),
        (
            false,
            2,
            (300, 1),
            false,
            "send-keys -H 1b 5b 4d 61 ff 22 1b 5b 4d 61 ff 22",
        ),
    ];
    for (up, n, at, sgr, want) in table {
        assert_eq!(wheel_report(up, n, at, sgr), [want], "{up} {at:?} {sgr}");
    }
    assert_eq!(
        wheel_report(true, 50, (0, 0), false)[0].len(),
        "send-keys -H".len() + 60 * 3
    );
}
