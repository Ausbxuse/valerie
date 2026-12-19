//! Reading and writing the pipe: one JSON line per command or event, a frame's pixels after its line.

use std::io::{self, BufRead, Write};

use crate::{Cmd, Event};

/// Bytes as lowercase hex (a favicon on the JSON pipe).
pub fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push(char::from_digit((x >> 4) as u32, 16).unwrap());
        s.push(char::from_digit((x & 15) as u32, 16).unwrap());
    }
    s
}

/// The bytes of [`hex`]'s text; None for text that is not hex.
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let d = |c: u8| (c as char).to_digit(16).map(|v| v as u8);
    s.as_bytes()
        .chunks(2)
        .map(|p| Some(d(p[0])? << 4 | d(p[1])?))
        .collect()
}

/// The console prefix a [`Cmd::Js`] script uses to answer: the host swallows
/// such console lines and sends [`Event::Reply`] instead.
pub const REPLY: &str = "\u{1}valerie:";

pub fn write_cmd(w: &mut impl Write, c: &Cmd) -> io::Result<()> {
    let mut line = serde_json::to_vec(c)?;
    line.push(b'\n');
    w.write_all(&line)?;
    w.flush()
}

pub fn read_cmd(r: &mut impl BufRead) -> io::Result<Option<Cmd>> {
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if line.trim().is_empty() {
            continue;
        }
        return serde_json::from_str(&line)
            .map(Some)
            .map_err(io::Error::other);
    }
}

impl Event {
    /// The bytes of pixels that follow this event on the wire.
    pub fn pixel_len(&self) -> Option<usize> {
        match self {
            Event::Frame { w, h, rect, .. } => {
                let [_, _, rw, rh] = rect.unwrap_or([0, 0, *w, *h]);
                Some(rw as usize * rh as usize * 4)
            }
            _ => None,
        }
    }
}

/// An event and, for a frame, its pixels.
pub fn write_event(w: &mut impl Write, e: &Event, pixels: Option<&[u8]>) -> io::Result<()> {
    let mut line = serde_json::to_vec(e)?;
    line.push(b'\n');
    w.write_all(&line)?;
    if let Some(p) = pixels {
        w.write_all(p)?;
    }
    w.flush()
}

/// The next event, with a frame's pixels read in full. `None` at end of stream.
pub fn read_event(r: &mut impl BufRead) -> io::Result<Option<(Event, Vec<u8>)>> {
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if line.trim().is_empty() {
            continue;
        }
        let e: Event = serde_json::from_str(&line).map_err(io::Error::other)?;
        let mut px = Vec::new();
        if let Some(n) = e.pixel_len() {
            if n > 64 << 20 {
                return Err(io::Error::other(format!("frame of {n} bytes is too big")));
            }
            px.resize(n, 0);
            r.read_exact(&mut px)?;
        }
        return Ok(Some((e, px)));
    }
}
