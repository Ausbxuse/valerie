//! The live and prefix keys' decisions (what modes.rs does; the prefix's under a user's tmux config too), key by key, and the panel's groups.

use super::*;
use crate::shell::keymap::Action;
use crate::term::keys::Mods;
use crate::term::prefix::{Bound, Config};
use crate::term::prefix_keys::prefix_in;

fn key(name: &str, mods: &str) -> Key {
    let on = |c| mods.contains(c);
    let mods = Mods {
        ctrl: on('c'),
        alt: on('a'),
        shift: on('s'),
        platform: on('p'),
    };
    Key {
        key: name.into(),
        mods,
        text: None,
    }
}

#[test]
fn live_keys() {
    let cases = [
        ("f", "c", false, Some(Live::Prefix)),
        ("f", "cp", false, Some(Live::Prefix)),
        ("f", "cs", false, None),
        ("f", "ca", false, None),
        ("f", "", false, None),
        // Alt-[ is the window's (fewer views); copy mode stays on C-f [ and PageUp
        ("[", "a", false, None),
        ("[", "ac", false, None),
        ("[", "", false, None),
        ("pageup", "", false, Some(Live::Copy(true))),
        ("pageup", "", true, None),
        ("pageup", "s", false, None),
        ("pageup", "p", false, None),
        ("pageup", "c", false, None),
        ("pagedown", "", false, None),
        ("g", "a", false, Some(Live::Window(Action::Maximise))),
        ("z", "a", true, Some(Live::Window(Action::Maximise))),
        ("g", "as", false, None),
        ("y", "a", false, Some(Live::SendLast)),
        ("y", "as", false, Some(Live::SendLast)),
        ("y", "", false, None),
    ];
    let c = Config::parse("");
    for (name, mods, alt_screen, want) in cases {
        assert_eq!(
            live_in(&c, &key(name, mods), alt_screen),
            want,
            "{mods} {name}"
        );
    }
    let mine = Config::parse("set -g prefix C-a");
    assert_eq!(live_in(&mine, &key("a", "c"), false), Some(Live::Prefix));
    assert_eq!(live_in(&mine, &key("f", "c"), false), None);
}

#[test]
fn prefix_keys() {
    let cases = [
        ("[", "", Some(Prefix::Copy)),
        ("[", "s", Some(Prefix::Copy)),
        ("f", "", Some(Prefix::Hints)),
        ("f", "s", Some(Prefix::Hints)),
        ("f", "c", Some(Prefix::PassThrough)),
        ("[", "a", None),
        ("f", "p", None),
        ("q", "", None),
    ];
    for (name, mods, want) in cases {
        let got = prefix_in(&Config::parse(""), &key(name, mods));
        assert_eq!(got, want.map(Bound::Act), "{mods} {name}");
    }
}

#[test]
fn prefix_window_keys() {
    use crate::shell::keymap::Action::*;
    let c = Config::parse("");
    let typed = |name: &str, text: &str, mods: &str| {
        let mut k = key(name, mods);
        k.text = Some(text.into());
        prefix_in(&c, &k)
    };
    let w = |a| Some(Bound::Act(Prefix::Window(a)));
    let cases = [
        (typed("5", "%", "s"), w(NewTerminal)),
        (typed("'", "\"", "s"), w(NewTerminal)),
        (typed("c", "c", ""), w(NewTerminal)),
        (typed("space", " ", ""), w(NewTerminal)),
        (typed("x", "x", ""), w(Close)),
        (typed("[", "{", "s"), w(MoveLeft)),
        (typed("]", "}", "s"), w(MoveRight)),
        (typed("z", "z", ""), w(Maximise)),
        (prefix_in(&c, &key("left", "")), w(FocusLeft)),
        (prefix_in(&c, &key("right", "")), w(FocusRight)),
        (typed("[", "[", ""), Some(Bound::Act(Prefix::Copy))),
        (typed(";", ":", "s"), Some(Bound::Act(Prefix::Prompt))),
        (typed("/", "?", "s"), w(KeysHelp)),
        (typed("f", "F", "s"), None),
        (typed("x", "x", "a"), None),
    ];
    for (i, (got, want)) in cases.into_iter().enumerate() {
        assert_eq!(got, want, "case {i}");
    }
}

/// The user's config over the app's table: their keys, their unbinds, their prefix.
#[test]
fn config_keys() {
    use crate::shell::keymap::Action::*;
    let c = Config::parse(
        "set -g prefix C-a\nbind a run-shell \"~/.local/bin/tmux/pane-manager.sh close\"\n\
         bind y run-shell -b \"last-command.sh copy\"\nunbind z\nbind C-p previous-window\n\
         bind I set-option -wF @idle '#{?@idle,0,1}'\nbind -n M-g resize-pane -Z\n",
    );
    let typed = |name: &str, mods: &str| {
        let mut k = key(name, mods);
        k.text = (!mods.contains('c')).then(|| name.into());
        prefix_in(&c, &k)
    };
    let act = |p| Some(Bound::Act(p));
    assert_eq!(typed("a", ""), act(Prefix::Window(Close)));
    assert_eq!(typed("y", ""), act(Prefix::SendLast));
    assert_eq!(typed("z", ""), None);
    assert_eq!(typed("p", "c"), None);
    assert_eq!(typed("a", "c"), act(Prefix::PassThrough));
    assert_eq!(typed("x", ""), act(Prefix::Window(Close)));
    let set = "set-option -wF @idle #{?@idle,0,1}".to_string();
    assert_eq!(typed("I", ""), Some(Bound::Tmux(set)));
    let g = super::super::prefix_keys::group(Box::leak(Box::new(c.clone())));
    assert_eq!(g.0, "After the prefix, Ctrl-a");
    assert_eq!(g.1[0], ("a".to_string(), "Close this terminal's column"));
    assert!(!g.1.iter().any(|r| r.0 == "z"));
}

#[test]
fn panel_groups() {
    let g = groups();
    let titles: Vec<_> = g.iter().map(|g| g.0).collect();
    assert!(titles[1].starts_with("After the prefix, "));
    assert_eq!(g[0].1[0].0, "PageUp");
    assert!(g[2].1.iter().any(|r| r.0 == "Ctrl-c Ctrl-[ Ctrl-g"));
}

/// Alt-h/j/k/l move between columns and agents from a terminal too (iter-864's agentterm:
/// `alt-h` is the app's FocusLeft): the terminal never keeps them for tmux, and the desk's keymap
/// has them.
#[test]
fn alt_hjkl_are_the_desks() {
    let c = Config::parse("");
    let desk = crate::keys::bind::Keymap::new("");
    let chord = |k| crate::shell::keymap::Chord {
        key: k,
        alt: true,
        shift: false,
        ctrl: false,
        platform: false,
    };
    let want = [
        ("h", Action::FocusLeft),
        ("l", Action::FocusRight),
        ("j", Action::NextWindow),
        ("k", Action::PrevWindow),
    ];
    for (k, action) in want {
        for alt_screen in [false, true] {
            assert_eq!(live_in(&c, &key(k, "a"), alt_screen), None, "alt+{k}");
        }
        assert_eq!(desk.action(chord(k)), Some(action), "alt+{k}");
    }
}
