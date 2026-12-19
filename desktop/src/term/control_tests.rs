//! Tests of `control`: reply framing, the notifications, octal unescaping, quoting.

use super::{Line, Note, Parser, Reply, quote, unescape};

fn feed_all(lines: &[&[u8]]) -> Vec<Line> {
    let mut p = Parser::default();
    lines.iter().filter_map(|l| p.feed(l)).collect()
}

fn reply(ok: bool, ours: bool, body: &[&[u8]]) -> Line {
    Line::Reply(Reply {
        ok,
        ours,
        body: body.iter().map(|b| b.to_vec()).collect(),
    })
}

#[test]
fn replies_table() {
    let table: Vec<(Vec<&[u8]>, Line)> = vec![
        (
            vec![b"%begin 1 10 1", b"%0 80x24", b"%end 1 10 1"],
            reply(true, true, &[b"%0 80x24"]),
        ),
        (
            vec![b"%begin 1 11 0", b"%end 1 99 1", b"bad", b"%error 1 11 0"],
            reply(false, false, &[b"%end 1 99 1", b"bad"]),
        ),
        (
            vec![b"%begin 1 12 1", b"", b"%end 1 12 1\r"],
            reply(true, true, &[b""]),
        ),
        (
            vec![b"%begin 1 13 1", b"%end 1 13 1"],
            reply(true, true, &[]),
        ),
    ];
    for (lines, want) in table {
        assert_eq!(feed_all(&lines), vec![want], "{lines:?}");
    }
}

#[test]
fn notifications_table() {
    let out = |pane, data: &[u8]| Note::Output {
        pane,
        data: data.to_vec(),
    };
    let table: Vec<(&[u8], Option<Note>)> = vec![
        (br"%output %3 hi\015\012", Some(out(3, b"hi\r\n"))),
        (b"%output %12 ", Some(out(12, b""))),
        (b"%output %12", Some(out(12, b""))),
        (b"%output 3 x", Some(Note::Other)),
        (
            br"%extended-output %4 120 : a\033[1m",
            Some(out(4, b"a\x1b[1m")),
        ),
        (b"%window-pane-changed @1 %2", Some(Note::Moved)),
        (b"%session-window-changed $1 @2", Some(Note::Moved)),
        (b"%session-changed $1 t", Some(Note::Moved)),
        (
            b"%layout-change @1 b25d,80x24,0,0,0 b25d,80x24,0,0,0 *",
            Some(Note::Layout),
        ),
        (b"%exit", Some(Note::Exit)),
        (b"%exit detached", Some(Note::Exit)),
        (b"%sessions-changed", Some(Note::Other)),
        (b"not a notification", None),
    ];
    for (line, want) in table {
        let got = Parser::default().feed(line);
        assert_eq!(
            got,
            want.map(Line::Note),
            "{}",
            String::from_utf8_lossy(line)
        );
    }
}

#[test]
fn notes_between_replies() {
    let got = feed_all(&[
        b"%begin 1 1 0",
        b"%end 1 1 0",
        b"%output %1 x",
        b"%begin 2 2 1",
        b"%output %1 inside is body",
        b"%end 2 2 1",
    ]);
    assert_eq!(got.len(), 3);
    assert_eq!(
        got[1],
        Line::Note(Note::Output {
            pane: 1,
            data: b"x".to_vec()
        })
    );
    assert_eq!(got[2], reply(true, true, &[b"%output %1 inside is body"]));
}

#[test]
fn unescape_table() {
    let table: &[(&[u8], &[u8])] = &[
        (b"hello", b"hello"),
        (b"", b""),
        ("\u{e9}\u{6f22}".as_bytes(), "\u{e9}\u{6f22}".as_bytes()),
        (br"a\015\012b", b"a\r\nb"),
        (br"\033[1m", b"\x1b[1m"),
        (br"\134", b"\\"),
        (br"\134033", b"\\033"),
        (br"\000\377", b"\x00\xff"),
        (br"\", b"\\"),
        (br"\01", b"\\01"),
        (br"\018", b"\\018"),
        (br"\777", b"\\777"),
    ];
    for (input, want) in table {
        assert_eq!(&unescape(input), want, "{}", String::from_utf8_lossy(input));
    }
}

#[test]
fn every_byte_round_trips() {
    let raw: Vec<u8> = (0u8..=255).collect();
    let mut escaped = Vec::new();
    for &b in &raw {
        match b < 0x20 || b == b'\\' {
            true => escaped.extend_from_slice(format!("\\{b:03o}").as_bytes()),
            false => escaped.push(b),
        }
    }
    assert_eq!(unescape(&escaped), raw);
}

#[test]
fn quoting() {
    let table = [("abc", "'abc'"), ("it's", "'it'\"'\"'s'"), ("", "''")];
    for (arg, want) in table {
        assert_eq!(quote(arg), want);
    }
}
