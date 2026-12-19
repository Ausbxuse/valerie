//! Inline pictures' protocol: passthrough split and held across chunks, queries answered as
//! iTerm2 without sixel, OSC 1337 read and sized in pane cells, base64, cell tags.

use super::*;

fn wrap(inner: &[u8]) -> Vec<u8> {
    let mut v = b"\x1bPtmux;".to_vec();
    for &b in inner {
        if b == 0x1b {
            v.push(0x1b);
        }
        v.push(b);
    }
    v.extend_from_slice(b"\x1b\\");
    v
}

#[test]
fn split_finds_passthrough_and_unescapes() {
    let mut s = b"ab".to_vec();
    s.extend(wrap(b"\x1b_Gi=1;AAAA\x1b\\"));
    s.extend_from_slice(b"\x1b[1mcd");
    let (p, used) = split(&s);
    assert_eq!(used, s.len());
    let want = [
        Piece::Text(b"ab"),
        Piece::Pass(b"\x1b_Gi=1;AAAA\x1b\\".to_vec()),
        Piece::Text(b"\x1b[1mcd"),
    ];
    assert_eq!(p, want);
}

#[test]
fn split_holds_unfinished_and_maybe_starts() {
    let s = wrap(b"\x1b[>q");
    for cut in 1..s.len() {
        let mut buf = b"x".to_vec();
        buf.extend_from_slice(&s[..cut]);
        let (p, used) = split(&buf);
        assert_eq!((p, used), (vec![Piece::Text(b"x")], 1), "cut {cut}");
    }
    assert_eq!(split(b"a\x1b["), (vec![Piece::Text(b"a\x1b[")], 3));
    assert_eq!(split(b"a\x1bP").1, 1);
}

#[test]
fn queries_are_answered_as_iterm2_without_sixel() {
    assert_eq!(reply_to(b"\x1b[>q"), Some(XTVERSION_REPLY));
    assert_eq!(reply_to(b"\x1b[0c"), Some(DA1_REPLY));
    assert_eq!(reply_to(b"\x1b_Gi=31,a=q;AAAA\x1b\\"), None);
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 0, 0, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode(data: &[u8]) -> String {
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |a, b| (a << 8) | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..=c.len() {
            out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
        out.push_str(&"=".repeat(3 - c.len()));
    }
    out
}

fn osc(w: u32, h: u32, args: &str) -> Vec<u8> {
    let b = encode(&png(w, h));
    format!("\x1b]1337;File=inline=1;{args}:{b}\x07").into_bytes()
}

#[test]
fn base64_round_trips() {
    for data in [&b""[..], b"a", b"ab", b"abc", b"\xff\x00\x10hello"] {
        assert_eq!(base64(encode(data).as_bytes()).unwrap(), data);
    }
    assert_eq!(base64(b"aGk=\n").unwrap(), b"hi");
    assert!(base64(b"a*b").is_none());
}

#[test]
fn iip_parses_and_sizes_in_pane_cells() {
    let i = parse_iip(&osc(
        40,
        64,
        "size=9;width=40px;height=64px;doNotMoveCursor=1",
    ))
    .unwrap();
    assert!(i.inline && i.stay);
    let t = decode(&i, (80, 24)).unwrap();
    assert_eq!((t.rgba.dimensions(), t.cols, t.rows), ((40, 64), 3, 2));
    let t = decode(
        &parse_iip(&osc(10, 10, "width=50%;height=4")).unwrap(),
        (80, 24),
    )
    .unwrap();
    assert_eq!((t.cols, t.rows), (40, 4));
    assert!(parse_iip(b"\x1b]1337;SetMark\x07").is_none());
    let download = String::from_utf8(osc(4, 4, "x=1"))
        .unwrap()
        .replace("inline=1", "inline=0");
    assert!(decode(&parse_iip(download.as_bytes()).unwrap(), (80, 24)).is_none());
}

#[test]
fn tags_round_trip() {
    assert_eq!(untag(&tag(7, 3, 12)), Some((7, 3, 12)));
    assert_eq!(untag("https://x"), None);
}
