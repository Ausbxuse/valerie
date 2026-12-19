//! Copy mode on a real emulator: motions, selections, yanks and searches.

use super::*;
use crate::term::keys::{Key, Mods};
use crate::term::screen::Screen;
use alacritty_terminal::vi_mode::ViMotion;

fn screen() -> Screen {
    let mut s = Screen::new(20, 4);
    for l in [
        "alpha one",
        "beta two",
        "gamma three",
        "delta four",
        "eps five",
    ] {
        s.feed(format!("{l}\r\n").as_bytes());
    }
    s.feed(b"$ ");
    s
}

fn key(name: &str, text: Option<&str>, ctrl: bool) -> Key {
    let mods = Mods {
        ctrl,
        ..Mods::default()
    };
    let text = text.map(str::to_string);
    Key {
        key: name.to_string(),
        mods,
        text,
    }
}

/// Types `keys`: letters as themselves, `<esc>` / `<cr>` / `<bs>` as keys.
fn run(s: &mut Screen, c: &mut Copy, keys: &str) -> Step {
    let mut last = Step::Stay;
    for k in keys.split_inclusive('>').flat_map(|p| {
        if let Some(i) = p.find('<') {
            let (a, b) = p.split_at(i);
            let mut v: Vec<Key> = a.chars().map(ch).collect();
            v.push(match &b[1..b.len() - 1] {
                "esc" => key("escape", None, false),
                "cr" => key("enter", None, false),
                "bs" => key("backspace", None, false),
                c if c.starts_with("C-") => key(&c[2..], None, true),
                name => key(name, None, false), // <pageup>, <home>, …
            });
            v
        } else {
            p.chars().map(ch).collect()
        }
    }) {
        last = c.key(&mut s.term, &k);
    }
    last
}

fn ch(c: char) -> Key {
    key(&c.to_lowercase().to_string(), Some(&c.to_string()), false)
}

#[test]
fn keys_table() {
    let cases: &[(&str, Step)] = &[
        ("q", Step::Exit),
        ("<esc>", Step::Exit),
        ("<C-c>", Step::Exit),
        ("ky", Step::Yank("eps five".into())),
        ("kkVjy", Step::Yank("delta four\neps five".into())),
        ("kk0vey", Step::Yank("delta".into())),
        ("kk0wv$y", Step::Yank("four".into())),
        ("ggy", Step::Yank("alpha one".into())),
        ("ggGy", Step::Yank("$".into())),
        ("?beta<cr>y", Step::Yank("beta two".into())),
        ("gg/a<cr>nvy", Step::Yank("a".into())),
        ("?ta<cr>nNy", Step::Yank("delta four".into())),
        ("ggvj<esc>y", Step::Yank("beta two".into())),
        ("/zzz<esc>y", Step::Yank("$".into())),
        ("<C-[>", Step::Exit),
        ("<C-g>", Step::Exit),
        ("<cr>", Step::Stay),
        ("kv<cr>", Step::Yank("s".into())),
        ("kY", Step::Yank("eps five".into())),
        ("kk0<C-v>jly", Step::Yank("de\nep".into())),
        ("kk0VV<C-v><C-v>y", Step::Yank("delta four".into())),
        ("gxgy", Step::Yank("$".into())),
    ];
    for (keys, want) in cases {
        let mut s = screen();
        let mut c = Copy::enter(&mut s.term, false);
        assert_eq!(&run(&mut s, &mut c, keys), want, "{keys}");
    }
}

#[test]
fn search_status_and_leave() {
    let mut s = screen();
    let mut c = Copy::enter(&mut s.term, false);
    run(&mut s, &mut c, "/nope");
    assert_eq!(c.status(&s.term), "/nope");
    run(&mut s, &mut c, "<cr>");
    assert!(c.status(&s.term).starts_with("/nope  not found"));
    Copy::leave(&mut s.term);
    assert!(!s.term.mode().contains(TermMode::VI));
    assert!(s.term.selection.is_none());
}

/// Each motion key moves the vi cursor as its alacritty motion does, from inside "delta four".
#[test]
fn motion_keys() {
    use ViMotion::*;
    let cases = [
        ("h", Left),
        ("j", Down),
        ("k", Up),
        ("l", Right),
        ("w", SemanticRight),
        ("b", SemanticLeft),
        ("e", SemanticRightEnd),
        ("W", WordRight),
        ("B", WordLeft),
        ("E", WordRightEnd),
        ("0", First),
        ("$", Last),
        ("^", FirstOccupied),
        ("H", High),
        ("M", Middle),
        ("L", Low),
        ("{", ParagraphUp),
        ("}", ParagraphDown),
        ("%", Bracket),
        ("<up>", Up),
        ("<down>", Down),
        ("<left>", Left),
        ("<right>", Right),
        ("<home>", First),
        ("<end>", Last),
    ];
    for (keys, motion) in cases {
        let (mut s, mut want) = (screen(), screen());
        let mut c = Copy::enter(&mut s.term, false);
        let mut c2 = Copy::enter(&mut want.term, false);
        run(&mut s, &mut c, &format!("kkll{keys}"));
        run(&mut want, &mut c2, "kkll");
        want.term.vi_motion(motion);
        assert_eq!(
            s.term.vi_mode_cursor.point, want.term.vi_mode_cursor.point,
            "{keys}"
        );
    }
}

/// The scrolling keys, as the scroll offset after each from the bottom of 30 lines on 4.
#[test]
fn scroll_keys() {
    let cases = [
        ("<C-u>", 2),
        ("<C-u><C-d>", 0),
        ("<C-b>", 4),
        ("<C-b><C-f>", 0),
        ("<C-y>", 1),
        ("<C-y><C-y><C-e>", 1),
        ("<pageup>", 4),
        ("<pageup><pageup><pagedown>", 4),
    ];
    for (keys, want) in cases {
        let mut s = Screen::new(20, 4);
        for i in 0..30 {
            s.feed(format!("line {i}\r\n").as_bytes());
        }
        let mut c = Copy::enter(&mut s.term, false);
        assert_eq!(run(&mut s, &mut c, keys), Step::Stay, "{keys}");
        assert_eq!(s.term.grid().display_offset(), want, "{keys}");
    }
}
