//! `valerie cd [DIR]` in one of the app's terminals (iter-864 shim_cli.rs `cd_run`): asks the app
//! over the shims' socket to make DIR the terminal's window's directory (new terminals start
//! there; running shells stay), or, without DIR, prints that directory.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::picker::winfield::expand;
use crate::shim::{SOCK_ENV, client, plan::Request};

/// The app answers `cd` at once; past this the shell gets its prompt back.
const WAIT: Duration = Duration::from_secs(3);
const USAGE: &str = "usage: valerie cd [DIR]   (no DIR: print the window's directory)";

/// DIR as an absolute folder (`~`, relative to `cwd`, `..` resolved as typed); `None`: no DIR.
pub fn parse(args: &[String], cwd: &Path, home: &str) -> Result<Option<String>, String> {
    match args {
        [] => Ok(None),
        [a] if a == "-h" || a == "--help" => Err(USAGE.into()),
        [a] => {
            let p = expand(a, home).map_or_else(|| cwd.join(a), PathBuf::from);
            let norm = normalize(&p);
            if norm.is_dir() {
                Ok(Some(norm.to_string_lossy().into_owned()))
            } else {
                Err(format!("valerie cd: {}: not a directory", norm.display()))
            }
        }
        _ => Err(USAGE.into()),
    }
}

/// `a/./b/../c` without touching the disk (symlinks stay as typed, as the shell's `cd`).
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// Its exit status: 0 with the window's directory printed, 1 refused or no app, 2 usage.
pub fn run(args: &[String]) -> i32 {
    let home = std::env::var("HOME").unwrap_or_default();
    let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
    let dir = match parse(args, &cwd, &home) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let pane = std::env::var("TMUX_PANE").ok();
    let session = pane.as_deref().and_then(client::session_of);
    let sock = std::env::var(SOCK_ENV).ok().filter(|s| !s.is_empty());
    let (Some(session), Some(sock)) = (session, sock) else {
        eprintln!("valerie cd: not in one of valerie's terminals ({SOCK_ENV} / TMUX_PANE unset)");
        return 1;
    };
    let req = Request {
        prog: "cd".into(),
        session,
        cwd: cwd.to_string_lossy().into_owned(),
        dir,
        ..Request::default()
    };
    match client::ask_within(&sock, &req, WAIT) {
        Ok(Some((_, Some(root)))) => {
            println!("{root}");
            0
        }
        Ok(_) => {
            eprintln!("valerie cd: refused (the terminal's window isn't the one shown)");
            1
        }
        Err(e) => {
            eprintln!("{}", failed(&e));
            1
        }
    }
}

/// What a failed ask means to the person typing: no app on the socket, no answer (the
/// socket isn't this terminal's app's: a shell on another host), or the app went away.
fn failed(e: &std::io::Error) -> String {
    use std::io::ErrorKind::{ConnectionRefused, NotFound, TimedOut, WouldBlock};
    match e.kind() {
        ConnectionRefused | NotFound => format!("valerie cd: valerie is not listening ({e})"),
        TimedOut | WouldBlock => format!(
            "valerie cd: no answer from valerie in {} s: run it in one of valerie's terminals on the machine valerie runs on",
            WAIT.as_secs()
        ),
        _ => format!("valerie cd: valerie went away ({e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::{failed, parse};
    use crate::shim::{client, plan::Request};
    use std::path::Path;
    use std::time::{Duration, Instant};

    #[test]
    fn a_socket_nothing_answers_on_fails_fast_and_says_why() {
        let dir = std::env::temp_dir().join(format!("valerie-cd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("mute.sock");
        let _ = std::fs::remove_file(&sock);
        let held = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let path = sock.to_string_lossy().into_owned();
        let start = Instant::now();
        let req = Request::default();
        let err = client::ask_within(&path, &req, Duration::from_millis(200)).unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(
            failed(&err).contains("no answer from valerie"),
            "{}",
            failed(&err)
        );
        drop(held);
        std::fs::remove_dir_all(&dir).unwrap();
        let err = client::ask_within(&path, &req, Duration::from_millis(200)).unwrap_err();
        assert!(failed(&err).contains("not listening"), "{}", failed(&err));
    }

    #[test]
    fn dir_is_made_absolute_as_the_shell_would() {
        let tmp = std::env::temp_dir();
        let t = tmp.to_string_lossy().into_owned();
        let a = |s: &str| vec![s.to_owned()];
        assert_eq!(parse(&[], &tmp, "/h"), Ok(None));
        assert_eq!(parse(&a("."), &tmp, "/h"), Ok(Some(t.clone())));
        assert_eq!(parse(&a("~"), Path::new("/"), &t), Ok(Some(t.clone())));
        assert_eq!(parse(&a("x/.."), &tmp, "/h"), Ok(Some(t.clone())));
        assert!(parse(&a("no-such-dir-here"), &tmp, "/h").is_err());
        assert!(
            parse(&a("-h"), &tmp, "/h")
                .unwrap_err()
                .starts_with("usage")
        );
    }
}
