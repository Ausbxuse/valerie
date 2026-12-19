//! One terminal column's control-mode client as a machine (no I/O): tmux's lines in; the commands to send and what the screen must do out. It shows the client's active pane and re-reads it (`capture-pane`) on attach, when the pane changes and when the layout does.

use std::collections::VecDeque;

use super::control::{Line, Note, Parser, Reply};
pub use super::mirror::Mirror;

/// What tmux holds for the shown pane, to replace the screen with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub cols: u16,
    pub rows: u16,
    /// The scrollback (`capture-pane -J`, oldest first) when re-read, empty when tmux has
    /// none; `None`: keep ours.
    pub history: Option<Vec<u8>>,
    /// The visible rows with their colours, one per line.
    pub screen: Vec<u8>,
    /// (column, row).
    pub cursor: (u16, u16),
    pub alternate: bool,
    pub cursor_visible: bool,
    /// The cursor the program asked for, as DECSCUSR's number (0: it never asked).
    pub cursor_style: u8,
    /// Which of `INPUT_MODES` the program has on.
    pub modes: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// A command line for tmux's stdin.
    Send(String),
    /// Output of the shown pane, for the emulator.
    Feed(Vec<u8>),
    Reload(Snapshot),
    /// The pane printed for the first time: call `settled` once its shell has had a moment to
    /// start reading keys (a starting prompt eats what it is sent while it queries the terminal).
    Printed,
    /// The shown pane's program and folder.
    Here {
        program: String,
        dir: String,
    },
    Exited,
    /// A `prefix :` command's answer: its first line, or tmux's error.
    Answer(Result<String, String>),
}

/// What a sent command's reply is for; replies come in the order commands were sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Ignore,
    History,
    Screen,
    Info { history: bool },
    Answer,
}

#[path = "session_lines.rs"]
mod lines;
#[path = "session_reread.rs"]
mod reread;
use lines::{HERE, SETUP};
pub use lines::{HISTORY, INPUT_MODES};

#[derive(Default)]
pub struct Session {
    /// `None`: the column's own session (its active pane, the app's settings).
    mirror: Option<Mirror>,
    parser: Parser,
    pending: VecDeque<Pending>,
    /// The pane shown, once the first re-read is in.
    pane: Option<u32>,
    history: Option<Vec<u8>>,
    screen: Option<Vec<u8>>,
    /// Output that came after a screen capture, until the capture is applied.
    held: Option<Vec<(u32, Vec<u8>)>>,
    size: Option<(u16, u16)>,
    /// Keys and pastes typed before the pane's shell is settled, sent in order once it is.
    queued: Vec<String>,
    printed: bool,
    settled: bool,
    /// The server is the user's own: the app's settings are never applied to it.
    theirs: bool,
    exited: bool,
    /// The column's own window (`@N`) and session, as tmux named them on attach.
    own: Option<(String, String)>,
}

impl Session {
    /// A session showing `mirror`'s pane; its keys are live from the first.
    pub fn mirror(mirror: Mirror) -> Self {
        let mirror = Some(mirror);
        Session {
            mirror,
            settled: true,
            ..Session::default()
        }
    }

    /// A session on the user's own server (a shell on another host): its settings stay theirs.
    pub fn theirs() -> Self {
        Session {
            theirs: true,
            ..Session::default()
        }
    }

    /// The commands to send once attached: the settings (the column's own server only), then
    /// a full re-read.
    pub fn start(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        let own = self.mirror.is_none() && !self.theirs;
        for line in SETUP.iter().filter(|_| own) {
            self.send(line.to_string(), Pending::Ignore, &mut out);
        }
        self.reread(true, &mut out);
        if self.mirror.is_none() {
            self.send(HERE.into(), Pending::Ignore, &mut out);
        }
        out
    }

    /// The column's own window id and session, once tmux has said (`None` on a mirror).
    pub fn own(&self) -> Option<(&str, &str)> {
        self.own.as_ref().map(|(w, s)| (w.as_str(), s.as_str()))
    }

    pub fn line(&mut self, line: &[u8]) -> Vec<Out> {
        let mut out = Vec::new();
        match self.parser.feed(line) {
            Some(Line::Reply(r)) if r.ours => self.reply(r, &mut out),
            Some(Line::Note(n)) => self.note(n, &mut out),
            _ => {}
        }
        out
    }

    pub fn eof(&mut self) -> Vec<Out> {
        self.exit()
    }

    /// The column fits `cols` × `rows` cells; tmux is told when that changes.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Vec<Out> {
        let mut out = Vec::new();
        if self.size != Some((cols, rows)) && cols > 0 && rows > 0 {
            self.size = Some((cols, rows));
            self.send(self.size_line(cols, rows), Pending::Ignore, &mut out);
        }
        out
    }

    /// Sizes the shown window to `cols` × `rows` (a mirror's own window only).
    pub fn size_line(&self, cols: u16, rows: u16) -> String {
        Mirror::size_line(self.mirror.as_ref(), cols, rows)
    }

    /// Commands whose replies don't matter (keys, paste); held until the pane is known (tmux
    /// drops keys sent before the client has its pane) and its shell has settled.
    pub fn commands(&mut self, lines: Vec<String>) -> Vec<Out> {
        let mut out = Vec::new();
        let lines = lines
            .into_iter()
            .map(|l| Mirror::aim(self.mirror.as_ref(), l));
        let lines = lines.collect::<Vec<_>>();
        if self.pane.is_none() || !self.settled {
            self.queued.extend(lines);
            return out;
        }
        for line in lines {
            self.send(line, Pending::Ignore, &mut out);
        }
        out
    }

    /// A command typed at `prefix :`, its reply wanted (`Out::Answer`).
    pub fn ask(&mut self, line: String) -> Vec<Out> {
        let mut out = Vec::new();
        let line = Mirror::aim(self.mirror.as_ref(), line);
        self.send(line, Pending::Answer, &mut out);
        out
    }

    fn send(&mut self, line: String, why: Pending, out: &mut Vec<Out>) {
        if !self.exited {
            self.pending.push_back(why);
            out.push(Out::Send(line));
        }
    }

    fn note(&mut self, note: Note, out: &mut Vec<Out>) {
        match note {
            Note::Output { pane, data } => match self.held.as_mut() {
                Some(held) => held.push((pane, data)),
                None if self.pane == Some(pane) => {
                    self.saw(&data, out);
                    out.push(Out::Feed(data));
                }
                None => {}
            },
            Note::Moved => self.reread(true, out),
            Note::Layout => self.reread(false, out),
            Note::Exit => out.extend(self.exit()),
            Note::Here(value) => {
                let (program, dir) = value.split_once(':').unwrap_or(("", &value));
                let (program, dir) = (program.to_owned(), dir.to_owned());
                out.push(Out::Here { program, dir });
            }
            Note::Other => {}
        }
    }

    fn exit(&mut self) -> Vec<Out> {
        if std::mem::replace(&mut self.exited, true) {
            return Vec::new();
        }
        self.pending.clear();
        vec![Out::Exited]
    }

    fn reply(&mut self, r: Reply, out: &mut Vec<Out>) {
        let body = || r.ok.then(|| r.body.join(&b'\n'));
        match self.pending.pop_front() {
            None | Some(Pending::Ignore) => {}
            Some(Pending::History) => self.history = body(),
            Some(Pending::Screen) => {
                self.screen = body();
                self.held.get_or_insert_with(Vec::new);
            }
            Some(Pending::Info { history }) => self.info(&r, history, out),
            Some(Pending::Answer) => out.push(Out::Answer(answer(&r))),
        }
    }

    /// The shell has started: the held keys go, and later ones straight away.
    pub fn settled(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        self.settled = true;
        for line in std::mem::take(&mut self.queued) {
            self.send(line, Pending::Ignore, &mut out);
        }
        out
    }
}

/// A reply as the prompt's note: its first line that says something, or tmux's error.
fn answer(r: &Reply) -> Result<String, String> {
    let text = String::from_utf8_lossy(&r.body.join(&b'\n')).into_owned();
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let first = first.chars().take(120).collect();
    if r.ok { Ok(first) } else { Err(first) }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
