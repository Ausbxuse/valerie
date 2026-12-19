//! Inline pictures' protocol, as iter-864's tmux-cc images: tmux passthrough (`ESC P tmux; … ESC \`)
//! taken out of a pane's output, the queries a program sends past tmux answered as an iTerm2
//! without sixel (so yazi picks its iTerm2 driver), and iTerm2's OSC 1337 `File=` read, decoded
//! and sized in cells. Pure: no gpui, no I/O.

use image::RgbaImage;

/// The pixels of one cell as programs in a pane see them: tmux reports 16×32 when no client
/// says otherwise (a control-mode client never does); yazi sizes its pictures by it.
pub const PANE_CELL_PX: (u32, u32) = (16, 32);

/// XTVERSION's answer: "iTerm2" makes yazi pick its inline-image driver.
pub const XTVERSION_REPLY: &[u8] = b"\x1bP>|iTerm2 3.5 (valerie)\x1b\\";
/// DA1's answer: VT220-class without sixel (4), so yazi never picks sixel.
pub const DA1_REPLY: &[u8] = b"\x1b[?62;22c";

const START: &[u8] = b"\x1bPtmux;";

/// One piece of a pane's output.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a [u8]),
    /// The unescaped body of one passthrough sequence.
    Pass(Vec<u8>),
}

/// `buf` as text and passthrough bodies, and how many bytes they used: the rest (an unfinished
/// passthrough, or what may start one) waits for the next chunk.
pub fn split(buf: &[u8]) -> (Vec<Piece<'_>>, usize) {
    let (mut out, mut pos, mut from) = (Vec::new(), 0, 0);
    while let Some(off) = buf[from..].iter().position(|&b| b == 0x1b) {
        let at = from + off;
        let rest = &buf[at..];
        if rest.len() < START.len() && START.starts_with(rest) {
            if at > pos {
                out.push(Piece::Text(&buf[pos..at]));
            }
            return (out, at);
        }
        if !rest.starts_with(START) {
            from = at + 1;
            continue;
        }
        if at > pos {
            out.push(Piece::Text(&buf[pos..at]));
        }
        let Some((body, end)) = body(buf, at + START.len()) else {
            return (out, at);
        };
        out.push(Piece::Pass(body));
        (pos, from) = (end, end);
    }
    if pos < buf.len() {
        out.push(Piece::Text(&buf[pos..]));
    }
    (out, buf.len())
}

/// A passthrough body from `j` (ESC ESC an escaped ESC, ESC \ its end) and where it ended.
fn body(buf: &[u8], mut j: usize) -> Option<(Vec<u8>, usize)> {
    let mut body = Vec::new();
    loop {
        match *buf.get(j)? {
            0x1b => match *buf.get(j + 1)? {
                b'\\' => return Some((body, j + 2)),
                b => {
                    body.push(0x1b);
                    if b != 0x1b {
                        body.push(b);
                    }
                    j += 2;
                }
            },
            b => {
                body.push(b);
                j += 1;
            }
        }
    }
}

/// The answer to a query sent past tmux, if it is one answered here.
pub fn reply_to(body: &[u8]) -> Option<&'static [u8]> {
    match body {
        b"\x1b[>q" | b"\x1b[>0q" => Some(XTVERSION_REPLY),
        b"\x1b[c" | b"\x1b[0c" => Some(DA1_REPLY),
        _ => None,
    }
}

/// An OSC 1337 `File=` sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iip {
    /// `inline=1`: shown (else a download, ignored).
    pub inline: bool,
    /// `width=` / `height=` as given (`N` cells, `Npx`, `N%`, `auto`).
    pub width: Option<String>,
    pub height: Option<String>,
    /// `doNotMoveCursor=1` (WezTerm's, yazi sends it).
    pub stay: bool,
    pub data: Vec<u8>,
}

/// `ESC ] 1337 ; File = args : base64 (BEL | ESC \)`.
pub fn parse_iip(body: &[u8]) -> Option<Iip> {
    let rest = body.strip_prefix(b"\x1b]1337;File=")?;
    let rest = (rest.strip_suffix(b"\x07")).or_else(|| rest.strip_suffix(b"\x1b\\"))?;
    let colon = rest.iter().position(|&b| b == b':')?;
    let mut i = Iip {
        inline: false,
        width: None,
        height: None,
        stay: false,
        data: Vec::new(),
    };
    for kv in std::str::from_utf8(&rest[..colon]).ok()?.split(';') {
        match kv.split_once('=') {
            Some(("inline", v)) => i.inline = v == "1",
            Some(("width", v)) => i.width = Some(v.to_string()),
            Some(("height", v)) => i.height = Some(v.to_string()),
            Some(("doNotMoveCursor", v)) => i.stay = v == "1",
            _ => {}
        }
    }
    i.data = base64(&rest[colon + 1..])?;
    Some(i)
}

/// Standard base64, blanks skipped, padding optional.
fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for &c in text
        .iter()
        .filter(|c| !c.is_ascii_whitespace() && **c != b'=')
    {
        acc = (acc << 6) | u32::from(value(c)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Cells for one side: `spec` as in OSC 1337, `px` the picture's size, `cell` the pixels per
/// cell programs assume, `avail` the cells there are.
fn cells(spec: Option<&str>, px: u32, cell: u32, avail: u16) -> Option<u16> {
    let from_px = |p: u32| p.div_ceil(cell.max(1)).max(1);
    let n = match spec.unwrap_or("auto") {
        "auto" | "" => from_px(px),
        s if s.ends_with("px") => from_px(s[..s.len() - 2].parse().ok()?),
        s if s.ends_with('%') => {
            (s[..s.len() - 1].parse::<u32>().ok()? * u32::from(avail) / 100).max(1)
        }
        s => s.parse::<u32>().ok()?.max(1),
    };
    Some(n.min(u32::from(u16::MAX)) as u16)
}

/// A decoded picture and the cell box it is fitted into.
pub struct Decoded {
    pub rgba: RgbaImage,
    pub cols: u16,
    pub rows: u16,
}

/// `iip`'s picture sized for a screen of `avail` (columns, rows); `None` when it is no inline
/// picture or does not decode.
pub fn decode(iip: &Iip, avail: (u16, u16)) -> Option<Decoded> {
    if !iip.inline {
        return None;
    }
    let rgba = image::load_from_memory(&iip.data).ok()?.into_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let cols = cells(iip.width.as_deref(), w, PANE_CELL_PX.0, avail.0)?;
    let rows = cells(iip.height.as_deref(), h, PANE_CELL_PX.1, avail.1)?;
    Some(Decoded { rgba, cols, rows })
}

/// The hyperlink that tags a cell as part of picture `n`, `dx`, `dy` cells from its top left:
/// a write over the cell drops it, scrolling carries it, so the picture follows its cells.
pub fn tag(n: u64, dx: u16, dy: u16) -> String {
    format!("valerie-image:{n}:{dx}:{dy}")
}

pub fn untag(uri: &str) -> Option<(u64, u16, u16)> {
    let mut it = uri.strip_prefix("valerie-image:")?.split(':');
    let mut next = || it.next()?.parse::<u64>().ok();
    Some((next()?, next()? as u16, next()? as u16))
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
