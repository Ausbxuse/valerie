//! The column's client end to end, against a private tmux server running `sh`: attach, resize, type a `printf` through `send-keys`, and read the coloured output off the emulated screen.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use futures::channel::mpsc::TryRecvError;

use super::Link;
use crate::term::keys::text_lines;
use crate::term::screen::Screen;
use crate::term::session::{Out, Session};

struct Private {
    dir: PathBuf,
    sock: String,
}

impl Private {
    fn start(session: &str) -> Private {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "valerie-term-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let sock = dir.join("sock").to_string_lossy().into_owned();
        let ok = Command::new("tmux")
            .args([
                "-S",
                &sock,
                "-f",
                "/dev/null",
                "new-session",
                "-d",
                "-s",
                session,
            ])
            .args(["-x", "80", "-y", "24", "sh"])
            .env_remove("TMUX")
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "start a private tmux server");
        Private { dir, sock }
    }

    fn ask(&self, args: &[&str]) -> String {
        let mut cmd = Command::new("tmux");
        let out = cmd.args(["-S", &self.sock]).args(args).env_remove("TMUX");
        String::from_utf8_lossy(&out.output().expect("tmux").stdout).into_owned()
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = Command::new("tmux")
            .args(["-S", &self.sock, "kill-session", "-t", "t"])
            .status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Carries out the session's outputs; true when the pane printed for the first time.
fn apply(outs: Vec<Out>, link: &mut Link, screen: &mut Screen) -> bool {
    let mut printed = false;
    for out in outs {
        match out {
            Out::Send(line) => link.send(&line).expect("write to tmux"),
            Out::Feed(bytes) => {
                screen.feed(&bytes);
            }
            Out::Reload(snap) => screen.reload(&snap),
            Out::Printed => printed = true,
            Out::Here { .. } | Out::Answer(_) => {}
            Out::Exited => panic!("tmux left"),
        }
    }
    printed
}

fn row_text(screen: &Screen, row: i32) -> String {
    let g = screen.term.grid();
    (0..g.columns())
        .map(|c| g[Line(row)][Column(c)].c)
        .collect()
}

/// The screen row holding `want` (not the typed command line), if any yet.
fn find_row(screen: &Screen, want: &str) -> Option<i32> {
    let rows = i32::try_from(screen.term.grid().screen_lines()).unwrap_or(0);
    (0..rows).find(|&r| {
        let t = row_text(screen, r);
        t.contains(want) && !t.contains("printf")
    })
}

#[test]
fn printf_output_reaches_the_screen() {
    let tmux = Private::start("t");
    let server = ["-S", tmux.sock.as_str(), "-f", "/dev/null"];
    let (mut link, mut rx) = Link::spawn(&server, "t", None).expect("spawn tmux -C");
    let mut session = Session::default();
    let mut screen = Screen::new(80, 24);
    apply(session.start(), &mut link, &mut screen);
    apply(session.resize(60, 10), &mut link, &mut screen);
    let mut typed = text_lines(r"printf 'hello \033[31mred\033[0m\n'");
    typed.push("send-keys Enter".into());
    apply(session.commands(typed), &mut link, &mut screen);
    let deadline = Instant::now() + Duration::from_secs(10);
    let row = loop {
        let resized = screen.term.grid().columns() == 60;
        if let Some(row) = find_row(&screen, "hello red").filter(|_| resized) {
            break row;
        }
        assert!(
            Instant::now() < deadline,
            "no output; screen:\n{}",
            row_text(&screen, 0)
        );
        match rx.try_recv() {
            Ok(line) => {
                if apply(session.line(&line), &mut link, &mut screen) {
                    apply(session.settled(), &mut link, &mut screen);
                }
            }
            Err(TryRecvError::Closed) => panic!("tmux closed the link"),
            Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let g = screen.term.grid();
    assert_eq!(
        (g.columns(), g.screen_lines()),
        (60, 10),
        "resized to the column"
    );
    let text = row_text(&screen, row);
    let at = text.find("red").expect("red");
    assert_eq!(g[Line(row)][Column(at)].fg, Color::Named(NamedColor::Red));
    assert_eq!(
        g[Line(row)][Column(0)].fg,
        Color::Named(NamedColor::Foreground)
    );
}

/// Runs tmux's lines through until `done` holds of the screen (`what`, in words).
fn until(
    (session, link, screen): (&mut Session, &mut Link, &mut Screen),
    rx: &mut futures::channel::mpsc::UnboundedReceiver<Vec<u8>>,
    what: &str,
    done: impl Fn(&Screen) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(screen) {
        assert!(Instant::now() < deadline, "never {what}");
        match rx.try_recv() {
            Ok(line) => {
                apply(session.line(&line), link, screen);
            }
            Err(TryRecvError::Closed) => panic!("tmux closed the link"),
            Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[test]
fn the_cursor_s_shape_survives_attach_and_window_switches() {
    let tmux = Private::start("t");
    let ask = |args: &[&str]| tmux.ask(args);
    // window 0 asked for a block and window 1 for an underline before any column is there
    let shape = |n: u8| format!("printf '\\033[{n} q'; exec sleep 60");
    ask(&["respawn-window", "-k", "-t", "t:0", &shape(2)]);
    ask(&["new-window", "-d", "-t", "t:1", &shape(4)]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while ask(&["list-windows", "-t", "t", "-F", "#{cursor_shape}"]) != "block\nunderline\n" {
        assert!(Instant::now() < deadline, "tmux never saw the shapes");
        std::thread::sleep(Duration::from_millis(20));
    }
    let server = ["-S", tmux.sock.as_str(), "-f", "/dev/null"];
    for _attach in 0..2 {
        let (mut link, mut rx) = Link::spawn(&server, "t", None).expect("spawn tmux -C");
        let (mut session, mut screen) = (Session::default(), Screen::new(80, 24));
        apply(session.start(), &mut link, &mut screen);
        for (window, want) in [
            ("t:0", CursorShape::Block),
            ("t:1", CursorShape::Underline),
            ("t:0", CursorShape::Block),
        ] {
            ask(&["select-window", "-t", window]);
            let col = (&mut session, &mut link, &mut screen);
            let is = |s: &Screen| s.term.cursor_style().shape == want;
            until(col, &mut rx, &format!("{want:?}"), is);
        }
    }
}

#[test]
fn mouse_reports_and_bracketed_paste_survive_attach_and_window_switches() {
    let tmux = Private::start("t");
    // window 0 asked for the mouse and bracketed pastes before any column is there
    let asks = "printf '\\033[?1002h\\033[?1006h\\033[?2004hasked'; exec sleep 60";
    tmux.ask(&["respawn-window", "-k", "-t", "t:0", asks]);
    let plain = "printf plain; exec sleep 60";
    tmux.ask(&["new-window", "-d", "-t", "t:1", plain]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !tmux
        .ask(&["capture-pane", "-p", "-t", "t:0"])
        .contains("asked")
        || !tmux
            .ask(&["capture-pane", "-p", "-t", "t:1"])
            .contains("plain")
    {
        assert!(Instant::now() < deadline, "the programs never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    let server = ["-S", tmux.sock.as_str(), "-f", "/dev/null"];
    let (mut link, mut rx) = Link::spawn(&server, "t", None).expect("spawn tmux -C");
    let (mut session, mut screen) = (Session::default(), Screen::new(80, 24));
    apply(session.start(), &mut link, &mut screen);
    for (window, text, want) in [
        ("t:0", "asked", (Some(true), true)),
        ("t:1", "plain", (None, false)),
        ("t:0", "asked", (Some(true), true)),
    ] {
        tmux.ask(&["select-window", "-t", window]);
        let col = (&mut session, &mut link, &mut screen);
        until(col, &mut rx, text, |s| row_text(s, 0).contains(text));
        let got = (screen.mouse_reports(), screen.bracketed_paste());
        assert_eq!(got, want, "{window}");
    }
}

#[test]
fn attached_term_sessions_are_busy() {
    let list = "term-1 1\nterm-2 0\nterm-3 2\nmain 1\nterm-x 1\n";
    assert_eq!(super::attached_terms(list), vec![1, 3]);
    assert!(super::attached_terms("").is_empty());
}

#[test]
fn a_closed_column_ends_only_its_own_window_by_id() {
    for session in ["term-3", "main-terms-3"] {
        let lines = super::end_lines(Some(("@12", session)));
        assert_eq!(lines[0], "kill-window -t @12");
        assert_eq!(lines[1], format!("kill-session -t ={session}"));
        assert!(!lines.iter().any(|l| l.contains("detach")));
    }
    for bad in [
        ("@12", "main"),
        ("12", "term-3"),
        ("@x", "term-3"),
        ("@1", "term-"),
    ] {
        assert!(super::end_lines(Some(bad)).is_empty(), "{bad:?}");
    }
    assert_eq!(super::end_lines(None), ["kill-window"]);
}
