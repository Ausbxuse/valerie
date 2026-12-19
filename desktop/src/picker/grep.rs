//! The `*` scope's live grep (iter-864's `live_grep`): `rg` in the window's folder, here or on the
//! window's host over its shared ssh connection, its lines streamed as rows in batches; a new
//! query drops the running search (the process is killed).

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use futures::channel::{mpsc::UnboundedSender, oneshot};

use super::item::{Go, Item, Kind};
use crate::term::control::quote;
use crate::term::remote::line_over_ssh;

/// Lines read at most per search.
const CAP: usize = 5000;
const BATCH: usize = 200;

/// A running `rg`; dropping it kills the process (and so ends its reader).
pub struct Job(Arc<Mutex<Option<Child>>>);

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(mut c) = self.0.lock().ok().and_then(|mut c| c.take()) {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// iter-864's `rg_args`: one row per matching line at its first hit, smart case.
fn args(query: &str) -> Vec<String> {
    let mut a: Vec<String> = [
        "--column",
        "--line-number",
        "--no-heading",
        "--with-filename",
        "--smart-case",
        "--color",
        "never",
        "--max-columns",
        "400",
        "--max-columns-preview",
        "--",
    ]
    .map(String::from)
    .to_vec();
    // The folder named: without a path, rg on a non-terminal stdin searches stdin instead.
    a.extend([query.into(), ".".into()]);
    a
}

/// `dir` with its leading `~` the home folder: a path here, a quoted shell word for `host`.
pub(super) fn home_dir(dir: &Path, host: Option<&str>) -> String {
    let d = dir.to_string_lossy();
    let rest = match d.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => rest,
        _ if host.is_some() => return quote(&d),
        _ => return d.into_owned(),
    };
    match host {
        Some(_) => format!("\"$HOME\"{}", quote(rest)),
        None => format!("{}{rest}", std::env::var("HOME").unwrap_or_default()),
    }
}

fn command(dir: &Path, host: Option<&str>, query: &str) -> Command {
    let at = home_dir(dir, host);
    let Some(host) = host else {
        let mut cmd = Command::new("rg");
        cmd.args(args(query)).current_dir(at);
        return cmd;
    };
    let words: Vec<String> = args(query).iter().map(|a| quote(a)).collect();
    line_over_ssh(host, &format!("cd {at} && rg {}", words.join(" ")))
}

/// Searches `dir` (on `host` when given) for `query`, sending rows in batches until the lines
/// end, the cap is reached, the job is dropped or the receiver is gone.
pub fn run(dir: PathBuf, host: Option<String>, query: &str, tx: UnboundedSender<Vec<Item>>) -> Job {
    let mut cmd = command(&dir, host.as_deref(), query);
    let dir = match host {
        None => PathBuf::from(home_dir(&dir, None)),
        Some(_) => dir,
    };
    stream(&mut cmd, CAP, tx, move |line| row(&dir, line)).0
}

/// Sent only for a complete stream with a successful exit. Losing the sender means
/// the rows cannot be used to infer that an old file disappeared.
pub(super) type Complete = oneshot::Receiver<()>;

/// Runs `cmd`, each line it prints (at most `cap`) made a row by `item` and sent in batches
/// until they end, the job is dropped or the receiver is gone.
pub(super) fn stream(
    cmd: &mut Command,
    cap: usize,
    tx: UnboundedSender<Vec<Item>>,
    mut item: impl FnMut(&str) -> Option<Item> + Send + 'static,
) -> (Job, Complete) {
    let (done, complete) = oneshot::channel();
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let slot = Arc::new(Mutex::new(None));
    let Ok(mut child) = cmd.spawn() else {
        return (Job(slot), complete);
    };
    let out = child.stdout.take();
    *slot.lock().expect("unpoisoned") = Some(child);
    let Some(out) = out else {
        return (Job(slot), complete);
    };
    let job = Job(slot.clone());
    std::thread::spawn(move || {
        let mut batch = Vec::with_capacity(BATCH);
        for (i, line) in BufReader::new(out).lines().enumerate() {
            let Some(line) = line.ok().filter(|_| i < cap) else {
                let _ = tx.unbounded_send(batch);
                return;
            };
            batch.extend(item(&line));
            if batch.len() == BATCH && tx.unbounded_send(batch.split_off(0)).is_err() {
                return;
            }
        }
        let _ = tx.unbounded_send(batch);
        drop(tx);
        let child = slot.lock().expect("unpoisoned").take();
        if let Some(mut child) = child
            && child.wait().is_ok_and(|status| status.success())
        {
            let _ = done.send(());
        }
    });
    (job, complete)
}

/// `path:line:col:text`, split at the first `:<digits>:<digits>:` (a path may hold `:`).
fn split(line: &str) -> Option<(&str, u32, &str)> {
    let mut from = 0;
    while let Some(off) = line[from..].find(':') {
        let c = from + off;
        let mut parts = line[c + 1..].splitn(3, ':');
        let (l, col, text) = (parts.next()?, parts.next(), parts.next());
        let num = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if c > 0
            && num(l)
            && let (Some(col), Some(text)) = (col, text)
            && num(col)
        {
            return Some((&line[..c], l.parse().ok()?, text));
        }
        from = c + 1;
    }
    None
}

/// A grep row: the line's text bright, `path:line` dim; Enter opens the file at the line.
pub fn row(dir: &Path, line: &str) -> Option<Item> {
    let (path, n, text) = split(line)?;
    let path = path.strip_prefix("./").unwrap_or(path);
    let go = Go::Line(dir.join(path), n);
    Some(Item::new(
        Kind::Grep,
        text.trim().to_string(),
        format!("{path}:{n}"),
        go,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_output_and_failed_listing_are_not_authoritative() {
        for (command, cap, success) in [
            ("true", 5, true),
            ("echo file", 5, true),
            ("echo file; exit 255", 5, false),
            ("echo file; echo more", 1, false),
        ] {
            let (tx, rx) = futures::channel::mpsc::unbounded();
            let (_job, complete) = stream(Command::new("sh").args(["-c", command]), cap, tx, |s| {
                Some(Item::file(Path::new("/p"), Path::new("/p").join(s)))
            });
            let files = futures::executor::block_on_stream(rx).flatten().count();
            assert_eq!(files, usize::from(command != "true"));
            assert_eq!(futures::executor::block_on(complete).is_ok(), success);
        }
    }

    #[test]
    fn rg_lines_become_rows() {
        let dir = Path::new("/p");
        for (line, want) in [
            (
                "src/main.rs:12:5:    fn main() {",
                Some(("fn main() {", "src/main.rs:12", "/p/src/main.rs", 12)),
            ),
            (
                "./a:b.txt:3:1:x:y",
                Some(("x:y", "a:b.txt:3", "/p/a:b.txt", 3)),
            ),
            ("no hits here", None),
            ("a:b:c", None),
        ] {
            assert_eq!(
                home_dir(Path::new("~/x y"), Some("hub1")),
                "\"$HOME\"'/x y'"
            );
            assert_eq!(home_dir(Path::new("/srv"), Some("hub1")), "'/srv'");
            let got = row(dir, line).map(|it| {
                let Go::Line(p, n) = it.go else { panic!() };
                (it.label, it.detail, p, n)
            });
            let want = want.map(|(l, d, p, n)| (l.into(), d.into(), PathBuf::from(p), n));
            assert_eq!(got, want, "{line}");
        }
    }
}
