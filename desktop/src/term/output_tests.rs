//! A pane's output: characters split across chunks survive, passthrough queries are answered,
//! an OSC 1337 picture tags its cells and moves the cursor past it, text over it takes its cells.

use alacritty_terminal::index::{Column, Line};

use super::*;

#[test]
fn utf8_tail_table() {
    let table: [(&[u8], usize); 6] = [
        (b"abc", 0),
        (b"a\xe6", 1),
        (b"a\xe6\xbc", 2),
        (b"a\xe6\xbc\xa2", 0),
        (b"\xf0\x9f\x98", 3),
        (b"\xc3\xa9", 0),
    ];
    for (bytes, want) in table {
        assert_eq!(incomplete_utf8_tail(bytes), want, "{bytes:?}");
    }
}

#[test]
fn a_character_split_across_chunks_survives() {
    let mut s = Screen::new(10, 2);
    s.feed(b"x\xe6\xbc");
    s.feed(b"\xa2y");
    let row = &s.term.grid()[Line(0)];
    let row: String = [0, 1, 3].iter().map(|&c| row[Column(c)].c).collect();
    assert_eq!(row, "x\u{6f22}y");
}

fn passthrough(inner: &[u8]) -> Vec<u8> {
    let mut v = b"\x1bPtmux;".to_vec();
    for &b in inner {
        v.extend_from_slice(if b == 0x1b {
            b"\x1b\x1b"
        } else {
            std::slice::from_ref(&b)
        });
    }
    v.extend_from_slice(b"\x1b\\");
    v
}

/// A 32x64 red PNG as OSC 1337: 2 cells wide, 2 rows tall at 16x32 per cell.
fn picture() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(32, 64, image::Rgba([255, 0, 0, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let text = encode(png.get_ref());
    format!("\x1b]1337;File=inline=1:{text}\x07").into_bytes()
}

fn encode(data: &[u8]) -> String {
    const B: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |a, b| (a << 8) | u32::from(*b)) << (8 * (3 - c.len()));
        (0..=c.len()).for_each(|i| out.push(B[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    out
}

#[test]
fn queries_are_answered_and_pictures_placed() {
    let mut s = Screen::new(10, 4);
    s.feed(&passthrough(b"\x1b[>q"));
    assert_eq!(s.replies, images::XTVERSION_REPLY);
    let pic = passthrough(&picture());
    let (a, b) = pic.split_at(pic.len() / 2);
    s.feed(b"ab");
    s.feed(a);
    s.feed(b);
    let tagged = |l: i32, c: usize| tag_of(&s, l, c);
    assert_eq!(tagged(0, 2), Some((1, 0, 0)));
    assert_eq!(tagged(1, 3), Some((1, 1, 1)));
    assert_eq!(tagged(0, 4), None);
    let cur = s.term.grid().cursor.point;
    assert_eq!((cur.line.0, cur.column.0), (1, 4), "right of its last row");
    assert_eq!(s.frame_pictures(4).0.len(), 1);
    s.feed(b"\x1b[H\x1b[2J");
    s.feed(b"x");
    assert!(s.frame_pictures(4).0.is_empty(), "the clear took its cells");
}

fn tag_of(s: &Screen, l: i32, c: usize) -> Option<(u64, u16, u16)> {
    let cell = &s.term.grid()[Line(l)][Column(c)];
    images::untag(cell.hyperlink()?.uri())
}
