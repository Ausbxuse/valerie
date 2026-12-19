//! Tests of the live keymap: the defaults, `[keys]` rebinding and how chords are spelt.

use super::*;
use crate::shell::keymap::Action::*;

fn alt(key: &str, shift: bool) -> Chord<'_> {
    Chord {
        key,
        alt: true,
        shift,
        ctrl: false,
        platform: false,
    }
}

#[test]
fn default_chords() {
    let map = Keymap::new("");
    for (key, shift, want) in [
        ("h", false, FocusLeft),
        ("H", true, MoveLeft),
        (",", false, MoveLeft),
        (".", false, MoveRight),
        ("=", false, Wider),
        ("-", false, Narrower),
        ("0", false, WidthPreset),
        ("d", false, ToggleAgent),
        ("O", true, Origin),
        ("space", false, NewTerminal),
        ("'", false, AgentNav),
        ("q", false, Desk(0)),
        ("t", false, Desk(4)),
        ("W", true, MoveDesk(1)),
        ("enter", false, NewDesk),
        ("N", true, NewEmptyDesk),
        (";", false, DeskBefore),
        ("A", true, CloseDesk),
    ] {
        assert_eq!(map.action(alt(key, shift)), Some(want), "{key} {shift}");
    }
    let f1 = Chord {
        alt: false,
        ..alt("f1", false)
    };
    assert_eq!(map.action(f1), Some(KeysHelp));
    let ctrl = |key, shift, alt| Chord {
        key,
        alt,
        shift,
        ctrl: true,
        platform: false,
    };
    assert_eq!(map.action(ctrl("P", true, false)), Some(PaletteOpen));
    assert_eq!(map.action(ctrl("p", false, false)), None);
    assert_eq!(map.action(ctrl("p", true, true)), None);
    for c in [alt("x", false), alt("j", true), alt("f", true)] {
        assert_eq!(map.action(c), None, "{c:?}");
    }
}

#[test]
fn keys_table_rebinds() {
    let toml = "theme = \"auto\"\n[keys]\n\"ctrl+t\" = \"terminal.new\" # mine\n\"alt+v\" = \"none\"\n\
                \"alt+d\" = \"todo.toggle\"\n\"alt+x\" = \"no.such\"\n[glass]\n\"alt+c\" = \"none\"\n";
    let map = Keymap::new(toml);
    let ctrl_t = Chord {
        ctrl: true,
        alt: false,
        ..alt("t", false)
    };
    assert_eq!(map.action(ctrl_t), Some(NewTerminal));
    assert_eq!(map.action(alt("space", false)), Some(NewTerminal));
    assert_eq!(map.action(alt("v", false)), None);
    assert_eq!(map.action(alt("d", false)), Some(Todo));
    assert_eq!(map.action(alt("c", false)), Some(Todo));
    assert_eq!(map.action(alt("x", false)), None);
    assert_eq!(
        map.labels(NewTerminal),
        ["Alt-Space", "Alt-Shift-Space", "Ctrl-t"]
    );
    assert!(map.labels(ToggleAgent).is_empty());
}

#[test]
fn chords_parse_and_label() {
    for (s, want) in [
        ("alt+shift+h", "Alt-Shift-h"),
        ("Alt-Shift-q", "Alt-Shift-q"),
        ("alt+Q", "Alt-Shift-q"),
        ("alt+-", "Alt--"),
        ("alt+=", "Alt-="),
        ("ctrl+shift+p", "Ctrl-Shift-p"),
        ("alt+return", "Alt-Enter"),
        ("f1", "F1"),
        ("ctrl+comma", "Ctrl-,"),
    ] {
        assert_eq!(parse(s).map(|b| label(&b)).as_deref(), Some(want), "{s}");
    }
    assert_eq!(parse("hyper+x"), None);
    assert_eq!(parse("alt+nope"), None);
}

#[test]
fn the_users_config_reads() {
    let Some(text) = crate::config::path().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return;
    };
    let map = Keymap::new(&text);
    let defaults = Keymap::new("").chords.len();
    if !text.contains("[keys]") {
        assert_eq!(map.chords.len(), defaults);
    }
    assert!(map.chords.len() + keys_table(&text).len() >= defaults);
}
