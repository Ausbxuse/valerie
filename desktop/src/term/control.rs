//! tmux control mode's lines: `%begin`…`%end`/`%error` frame a command's reply, any other `%` line is a notification; read into the few the terminal column acts on (no I/O).

/// One command's framed reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub ok: bool,
    /// Flag bit 0: the command came from this client (not from tmux's own attach).
    pub ours: bool,
    /// Bytes: `capture-pane -e` output need not be UTF-8.
    pub body: Vec<Vec<u8>>,
}

/// The notifications the column acts on; the rest are `Other`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// A pane's output (`%output`, `%extended-output`), unescaped.
    Output {
        pane: u32,
        data: Vec<u8>,
    },
    /// The client now shows another window or pane.
    Moved,
    /// A window of the session was resized or split.
    Layout,
    /// The client left (session gone or detached).
    Exit,
    /// The shown pane's program and folder changed (`%subscription-changed here`), as `PROGRAM:PATH`.
    Here(String),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Reply(Reply),
    Note(Note),
}

struct Open {
    number: u64,
    reply: Reply,
}

/// Lines in, replies and notifications out; holds an open reply between its lines.
#[derive(Default)]
pub struct Parser {
    open: Option<Open>,
}

impl Parser {
    /// Feeds one line without its `\n`; `Some` when it completes a reply or is a notification.
    pub fn feed(&mut self, line: &[u8]) -> Option<Line> {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let Some(open) = self.open.as_mut() {
            let close = |kw: &[u8]| {
                line.strip_prefix(kw)
                    .and_then(guard)
                    .is_some_and(|(n, _)| n == open.number)
            };
            let ok = match (close(b"%end "), close(b"%error ")) {
                (true, _) => true,
                (_, true) => false,
                _ => {
                    open.reply.body.push(line.to_vec());
                    return None;
                }
            };
            let mut reply = self.open.take()?.reply;
            reply.ok = ok;
            return Some(Line::Reply(reply));
        }
        if let Some((number, flags)) = line.strip_prefix(b"%begin ").and_then(guard) {
            let reply = Reply {
                ok: false,
                ours: flags & 1 == 1,
                body: Vec::new(),
            };
            self.open = Some(Open { number, reply });
            return None;
        }
        let rest = line.strip_prefix(b"%")?;
        Some(Line::Note(note(rest)))
    }
}

/// `TIME NUMBER FLAGS` after `%begin`/`%end`/`%error`: (number, flags).
fn guard(rest: &[u8]) -> Option<(u64, u32)> {
    let s = std::str::from_utf8(rest).ok()?;
    let mut it = s.split(' ');
    it.next()?.parse::<u64>().ok()?;
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

fn note(rest: &[u8]) -> Note {
    let (name, args) = match rest.iter().position(|&b| b == b' ') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, &b""[..]),
    };
    match name {
        b"output" => output(args, false).unwrap_or(Note::Other),
        b"extended-output" => output(args, true).unwrap_or(Note::Other),
        b"window-pane-changed" | b"session-window-changed" | b"session-changed" => Note::Moved,
        b"layout-change" => Note::Layout,
        b"exit" => Note::Exit,
        b"subscription-changed" => here(args).unwrap_or(Note::Other),
        _ => Note::Other,
    }
}

/// `%N DATA`, or `%N AGE … : DATA` for extended output.
fn output(args: &[u8], extended: bool) -> Option<Note> {
    let space = args.iter().position(|&b| b == b' ').unwrap_or(args.len());
    let pane = std::str::from_utf8(args[..space].strip_prefix(b"%")?)
        .ok()?
        .parse()
        .ok()?;
    let data = args.get(space + 1..).unwrap_or_default();
    let data = match extended {
        false => data,
        true => {
            let at = data.windows(3).position(|w| w == b" : ")?;
            &data[at + 3..]
        }
    };
    Some(Note::Output {
        pane,
        data: unescape(data),
    })
}

/// `here $S @W I %P … : VALUE`: the `here` subscription's new value.
fn here(args: &[u8]) -> Option<Note> {
    let rest = args.strip_prefix(b"here ")?;
    let at = rest.windows(3).position(|w| w == b" : ")?;
    Some(Note::Here(
        String::from_utf8_lossy(&rest[at + 3..]).into_owned(),
    ))
}

/// tmux writes each byte below 0x20 and `\` as `\` and three octal digits; anything else,
/// UTF-8 included, as is. A malformed escape keeps its bytes.
pub fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let octal = data.get(i + 1..i + 4).and_then(|d| {
            if !d.iter().all(|b| (b'0'..=b'7').contains(b)) {
                return None;
            }
            let v = d.iter().fold(0u32, |a, b| a * 8 + u32::from(b - b'0'));
            u8::try_from(v).ok()
        });
        match (data[i], octal) {
            (b'\\', Some(v)) => {
                out.push(v);
                i += 4;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

/// Single quotes stop every tmux expansion; a quote inside becomes `'"'"'`.
pub fn quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\"'\"'"))
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;
