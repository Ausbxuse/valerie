//! Tests of `keys`: keystrokes to notation, notation to commands, counts and the query line.

use super::{Cmd, KeyParser, Parsed, Table, command, notation};

#[test]
fn keystrokes_in_nvim_notation() {
    // (key, key_char, ctrl, shift, want)
    let check = [
        ("j", Some("j"), false, false, "j"),
        ("g", Some("G"), false, true, "G"),
        ("g", None, false, true, "G"),
        ("d", None, true, false, "<C-d>"),
        ("space", Some(" "), false, false, "<Space>"),
        ("space", Some(" "), false, true, "<S-Space>"),
        ("enter", None, false, false, "<CR>"),
        ("escape", None, false, false, "<Esc>"),
        ("=", Some("+"), false, true, "+"),
        (",", Some("<"), false, true, "<lt>"),
        ("pagedown", None, false, false, "<PageDown>"),
    ];
    for (key, ch, ctrl, shift, want) in check {
        assert_eq!(notation(key, ch, ctrl, shift), want, "{key} {ch:?}");
    }
}

#[test]
fn commands() {
    use Table::{Image, Pdf, Video};
    let check: &[(Table, &str, u32, Option<Cmd>)] = &[
        (Pdf, "j", 0, Some(Cmd::Scroll(1.0))),
        (Pdf, "j", 3, Some(Cmd::Scroll(3.0))),
        (Pdf, "K", 2, Some(Cmd::Page(-2))),
        (Pdf, "<Space>", 0, Some(Cmd::Screen(1.0))),
        (Pdf, "d", 0, Some(Cmd::Screen(0.5))),
        (Pdf, "gg", 0, Some(Cmd::Top)),
        (Pdf, "G", 7, Some(Cmd::Goto(7))),
        (Pdf, "-", 0, Some(Cmd::Zoom(1.0 / 1.2))),
        (Pdf, "0", 0, Some(Cmd::ZoomFit)),
        (Pdf, "<Esc>", 0, Some(Cmd::Clear)),
        (Pdf, "x", 0, None),
        (Image, "n", 0, Some(Cmd::File(1))),
        (Image, "p", 2, Some(Cmd::File(-2))),
        (Image, "l", 0, Some(Cmd::Pan(1.0, 0.0))),
        (Video, "<Space>", 0, Some(Cmd::PlayPause)),
        (Video, "h", 2, Some(Cmd::Seek(-10.0))),
        (Video, "0", 0, Some(Cmd::Volume(5.0))),
        (Video, "<lt>", 0, Some(Cmd::Speed(-1))),
        (Video, "gg", 0, Some(Cmd::SeekStart)),
    ];
    for (table, key, count, want) in check {
        assert_eq!(
            &command(*table, key, *count, None),
            want,
            "{table:?} {count}{key}"
        );
    }
    let back = command(Pdf, "?", 0, Some("x"));
    assert_eq!(back, Some(Cmd::Search("x".into(), true)));
    assert_eq!(command(Pdf, "/", 0, Some("  ")), None);
}

#[test]
fn counts_prefix_and_query() {
    let mut p = KeyParser::default();
    let check: &[(&str, Parsed, &str)] = &[
        ("1", Parsed::Pending, "1"),
        ("2", Parsed::Pending, "12"),
        ("G", Parsed::Cmd(Cmd::Goto(12)), ""),
        ("g", Parsed::Pending, "g"),
        ("g", Parsed::Cmd(Cmd::Top), ""),
        ("0", Parsed::Cmd(Cmd::ZoomFit), ""),
        ("/", Parsed::Pending, "/"),
        ("o", Parsed::Pending, "/o"),
        ("<Space>", Parsed::Pending, "/o "),
        ("x", Parsed::Pending, "/o x"),
        ("<BS>", Parsed::Pending, "/o "),
        ("<CR>", Parsed::Cmd(Cmd::Search("o ".into(), false)), ""),
        ("q", Parsed::Other, ""),
        ("?", Parsed::Pending, "?"),
        ("<BS>", Parsed::Pending, ""),
        ("3", Parsed::Pending, "3"),
        ("j", Parsed::Cmd(Cmd::Scroll(3.0)), ""),
    ];
    for (key, want, pending) in check {
        assert_eq!(&p.feed(Table::Pdf, key), want, "{key}");
        assert_eq!(p.pending(), *pending, "after {key}");
    }
    assert_eq!(p.feed(Table::Video, "9"), Parsed::Cmd(Cmd::Volume(-5.0)));
}
