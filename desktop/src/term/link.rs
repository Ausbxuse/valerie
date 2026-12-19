//! A terminal column's tmux control-mode client (`tmux -C`): here, an agent's mirrored pane, or a window on another host over ssh; its stdout read line by line on a thread into a channel, which ends when tmux does, commands written to its stdin; and the tmux queries that pick a column's number (busy, taken here).

use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use valerie_proto::PaneAt;

use super::remote;

/// The app's own tmux server for terminal columns, apart from the user's own tmux.
pub const SERVER: &[&str] = &["-L", "valerie-term", "-f", "/dev/null"];

pub struct Link {
    child: Option<Child>,
    stdin: ChildStdin,
    farewell: Vec<String>,
    /// The farewell ends the session: nothing is sent after it.
    ends: bool,
}

impl Link {
    /// Attaches to `session` on the server named by `server` (tmux's `-L`/`-S`/`-f` options),
    /// creating it in `cwd` (the home folder when that isn't a folder) if it doesn't exist.
    /// Lines arrive without their `\n`.
    pub fn spawn(
        server: &[&str],
        session: &str,
        cwd: Option<&str>,
    ) -> io::Result<(Link, UnboundedReceiver<Vec<u8>>)> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let dir = cwd
            .filter(|d| std::path::Path::new(d).is_dir())
            .unwrap_or(&home);
        let child = Command::new("tmux")
            .args(server)
            .args(["-C", "new-session", "-A", "-s", session, "-c", dir])
            .args(crate::shim::setup::session_args())
            .env_remove("TMUX")
            .env("SHELL", login_shell())
            // A development shell's prompt would leak into every terminal.
            .env_remove("PS1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Link::piped(child)
    }

    /// Attaches to `at`'s session on its machine's tmux (over ssh unless it is this one),
    /// leaving that server's settings alone.
    pub fn mirror(at: &PaneAt) -> io::Result<(Link, UnboundedReceiver<Vec<u8>>)> {
        let mut cmd = mirror_command(at, &this_machine());
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Link::piped(child)
    }

    /// Attaches to column `n`'s own window on `host` (`remote::shell_line`): a `fresh` one made
    /// in `cwd`, a restored one reattached (made in `cwd` when gone).
    pub fn remote(
        host: &str,
        n: usize,
        cwd: Option<&str>,
        fresh: bool,
    ) -> io::Result<(Link, UnboundedReceiver<Vec<u8>>)> {
        let line = remote::shell_line(&remote::server(), n, cwd, fresh);
        let child = remote::line_over_ssh(remote::alias(host), &line)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Link::piped(child)
    }

    /// Reads `child`'s lines on a thread into the channel.
    fn piped(mut child: Child) -> io::Result<(Link, UnboundedReceiver<Vec<u8>>)> {
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("tmux without pipes"));
        };
        let (tx, rx) = unbounded();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                let text = line.strip_suffix(b"\n").unwrap_or(&line).to_vec();
                if tx.unbounded_send(text).is_err() {
                    return;
                }
                line.clear();
            }
        });
        let child = Some(child);
        let farewell = Vec::new();
        Ok((
            Link {
                child,
                stdin,
                farewell,
                ends: false,
            },
            rx,
        ))
    }

    /// Lines sent when the link closes, before it detaches (a mirror's size put back).
    pub fn on_close(&mut self, lines: Vec<String>) {
        self.farewell = lines;
    }

    /// Ends the column's own shell when the link closes (the column closed; quitting the app
    /// keeps it): `end_lines`, and no `detach-client` after them, which with the client gone
    /// would detach another column's. Never on a mirror: its farewell gives back another's pane.
    pub fn end_on_close(&mut self, own: Option<(&str, &str)>) {
        if self.farewell.is_empty() {
            self.farewell = end_lines(own);
            self.ends = true;
        }
    }

    /// Writes one command line; tmux answers each with a reply block, in order.
    pub fn send(&mut self, line: &str) -> io::Result<()> {
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()
    }
}

/// What tmux reports for `session`'s active pane in `format` (`#{pane_current_path}`), read
/// once when asked; `None` when the session is gone.
pub fn pane_says(server: &[&str], session: &str, format: &str) -> Option<String> {
    let out = Command::new("tmux")
        .args(server)
        .args([
            "display-message",
            "-p",
            "-t",
            &format!("={session}:"),
            format,
        ])
        .env_remove("TMUX")
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim_end().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// The `term-N` numbers whose sessions another client (another window of the app, or a second
/// app) is attached to: a new column must not share them; detached ones are adopted.
pub fn busy_numbers(server: &[&str]) -> Vec<usize> {
    let out = Command::new("tmux")
        .args(server)
        .args(["list-sessions", "-F", "#{session_name} #{session_attached}"])
        .env_remove("TMUX")
        .stderr(Stdio::null())
        .output();
    out.map_or_else(
        |_| Vec::new(),
        |o| attached_terms(&String::from_utf8_lossy(&o.stdout)),
    )
}

/// Every `term-N` number with a session on `server`, attached or not: a new column takes none
/// of them (as iter-864, a new terminal is a new shell in its window's folder, never a closed
/// column's).
pub fn taken_here(server: &[&str]) -> Vec<usize> {
    let out = Command::new("tmux")
        .args(server)
        .args(["list-sessions", "-F", "#{session_name}"])
        .env_remove("TMUX")
        .stderr(Stdio::null())
        .output();
    let list = out.map_or_else(
        |_| String::new(),
        |o| String::from_utf8_lossy(&o.stdout).into(),
    );
    remote::numbered(&list, "term")
}

/// `list-sessions` lines (`NAME ATTACHED`) to the numbers of attached `term-N` sessions.
pub fn attached_terms(list: &str) -> Vec<usize> {
    let attached = |line: &&str| line.rsplit(' ').next().is_some_and(|n| n != "0");
    let number = |line: &str| line.split(' ').next()?.strip_prefix("term-")?.parse().ok();
    list.lines().filter(attached).filter_map(number).collect()
}

/// The lines that end a column's own shell: its window `@N` and its session, as tmux named
/// them on attach (never `main` nor another column's: anything else ends nothing). Closed before
/// tmux said, the client still shows the window made for it, so that one goes.
pub fn end_lines(own: Option<(&str, &str)>) -> Vec<String> {
    let Some((window, session)) = own else {
        return vec!["kill-window".into()];
    };
    let id = window
        .strip_prefix('@')
        .is_some_and(|n| n.parse::<u32>().is_ok());
    let column = ["term-", "main-terms-"].iter().any(|p| {
        let n = session.strip_prefix(p).unwrap_or("x");
        n.parse::<usize>().is_ok()
    });
    match id && column {
        true => vec![
            format!("kill-window -t {window}"),
            format!("kill-session -t ={session}"),
        ],
        false => Vec::new(),
    }
}

/// The user's login shell from the user database: `SHELL` can be a development shell's bash.
fn login_shell() -> String {
    let user = std::env::var("USER").unwrap_or_default();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let entry = passwd
        .lines()
        .find(|l| l.split(':').next() == Some(user.as_str()));
    let shell = entry
        .and_then(|l| l.rsplit(':').next())
        .filter(|s| !s.is_empty());
    shell.map_or_else(|| "/bin/sh".into(), str::to_owned)
}

/// This machine's short name, as servers call themselves.
pub fn this_machine() -> String {
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    name.trim().split('.').next().unwrap_or_default().to_owned()
}

/// `tmux -C attach` on `at`'s server: run here when `at.host` is `here`, else through ssh.
fn mirror_command(at: &PaneAt, here: &str) -> Command {
    let tmux = ["tmux", "-S", &at.socket, "-C", "attach-session", "-t"];
    let target = format!("={}", at.session);
    if at.host.is_empty() || at.host == here {
        let mut cmd = Command::new(tmux[0]);
        cmd.args(&tmux[1..]).arg(target).env_remove("TMUX");
        return cmd;
    }
    let mut words: Vec<String> = tmux.iter().map(|w| w.to_string()).collect();
    words.push(target);
    remote::over_ssh(&at.host, &words)
}

/// Ends the client only: the session and its shell stay in the tmux server. With farewell
/// lines, they go first and the client detaches by itself (waited for off this thread).
impl Drop for Link {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        if self.farewell.is_empty() {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        for line in std::mem::take(&mut self.farewell) {
            let _ = self.send(&line);
        }
        if !self.ends {
            let _ = self.send("detach-client");
        }
        std::thread::spawn(move || {
            for _ in 0..30 {
                if child.try_wait().is_ok_and(|s| s.is_some()) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod mirror_tests;
