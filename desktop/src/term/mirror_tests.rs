//! A mirror end to end, against a private tmux server: an agent's pane in a window that isn't
//! current is sized to the column and typed into, leaving the other window, the server's settings
//! and (once let go) the window's size as they were.

use std::process::Command;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use futures::channel::mpsc::{TryRecvError, UnboundedReceiver};
use valerie_proto::PaneAt;

use super::Link;
use crate::term::keys::text_lines;
use crate::term::screen::Screen;
use crate::term::session::{Mirror, Out, Session};

struct Private(std::path::PathBuf, String);

impl Private {
    /// Session `a`: window `@0` (the "agent", 80×24) and window `@1`, current.
    fn start() -> Private {
        let dir = std::env::temp_dir().join(format!("valerie-mirror-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let sock = dir.join("sock").to_string_lossy().into_owned();
        let p = Private(dir, sock);
        p.tmux(&[
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-s",
            "a",
            "-x",
            "80",
            "-y",
            "24",
        ]);
        p.tmux(&["new-window", "-d", "-t", "a:"]);
        p.tmux(&["select-window", "-t", "a:@1"]);
        p
    }

    fn tmux(&self, args: &[&str]) -> String {
        let mut cmd = Command::new("tmux");
        cmd.args(["-S", &self.1]).args(args).env_remove("TMUX");
        let out = cmd.output().expect("tmux");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn says(&self, target: &str, format: &str) -> String {
        self.tmux(&["display-message", "-p", "-t", target, format])
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        self.tmux(&["kill-session", "-t", "a"]);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs the session against tmux until `done` holds of the screen.
fn until(
    s: &mut Session,
    link: &mut Link,
    rx: &mut UnboundedReceiver<Vec<u8>>,
    screen: &mut Screen,
    done: impl Fn(&Screen) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(screen) {
        assert!(Instant::now() < deadline, "timed out");
        match rx.try_recv() {
            Ok(line) => {
                for out in s.line(&line) {
                    match out {
                        Out::Send(l) => link.send(&l).expect("send"),
                        Out::Feed(b) => {
                            screen.feed(&b);
                        }
                        Out::Reload(snap) => screen.reload(&snap),
                        _ => {}
                    }
                }
            }
            Err(TryRecvError::Closed) => panic!("tmux closed"),
            Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

fn text(screen: &Screen) -> String {
    let g = screen.term.grid();
    let rows = 0..i32::try_from(g.screen_lines()).unwrap_or(0);
    let row = |r| {
        (0..g.columns())
            .map(|c| g[Line(r)][Column(c)].c)
            .collect::<String>()
    };
    rows.map(row).collect::<Vec<_>>().join("\n")
}

fn sends(link: &mut Link, outs: Vec<Out>) {
    for out in outs {
        if let Out::Send(l) = out {
            link.send(&l).expect("send");
        }
    }
}

#[test]
fn types_into_and_sizes_only_its_pane_then_puts_the_size_back() {
    let t = Private::start();
    let pane = t.says("a:@0", "#{pane_id}");
    let at = PaneAt {
        host: String::new(),
        socket: t.1.clone(),
        session: "a".into(),
        window: "@0".into(),
        pane: pane.clone(),
        cols: 80,
        rows: 24,
    };
    let mut s = Session::mirror(Mirror {
        pane,
        window: "@0".into(),
    });
    let (mut link, mut rx) = Link::mirror(&at).expect("tmux -C attach");
    link.on_close(vec![s.size_line(at.cols, at.rows)]);
    let mut screen = Screen::new(80, 24);
    sends(&mut link, s.start());
    sends(&mut link, s.resize(50, 10));
    let mut typed = text_lines("echo mirrored-$((6*7))");
    typed.push("send-keys Enter".into());
    sends(&mut link, s.commands(typed));
    let seen = |sc: &Screen| text(sc).contains("mirrored-42");
    until(&mut s, &mut link, &mut rx, &mut screen, seen);
    assert_eq!(t.says("a:@0", "#{window_width}x#{window_height}"), "50x10");
    assert_eq!(
        t.says("a", "#{window_id}"),
        "@1",
        "the current window stays"
    );
    let other = t.tmux(&["capture-pane", "-p", "-t", "a:@1"]);
    assert!(
        !other.contains("mirrored"),
        "only the agent's pane got the keys"
    );
    assert_eq!(
        t.tmux(&["show", "-gv", "status"]),
        "on",
        "the server's settings stay"
    );
    drop(link);
    let deadline = Instant::now() + Duration::from_secs(5);
    while t.says("a:@0", "#{window_width}x#{window_height}") != "80x24" {
        assert!(Instant::now() < deadline, "the size wasn't put back");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(t.tmux(&["list-clients"]), "", "detached");
}
