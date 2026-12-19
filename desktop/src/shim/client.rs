//! The binary run as a shim: asks the app over `VALERIE_OPEN_SOCK` and blocks until the view closes (writing yazi's `--cwd-file`), else execs the real program from the rest of PATH.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::os::unix::{net::UnixStream, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::plan::{self, Env, Plan, Request};
use super::{BIN_ENV, NAMES, SOCK_ENV};

/// When the binary runs under a shim's name: its exit status (it never returns when it execs
/// the real program). `None`: the app itself.
pub fn run() -> Option<i32> {
    let mut argv = std::env::args_os();
    let arg0 = argv.next()?;
    let name = Path::new(&arg0).file_name()?.to_str()?;
    let prog = NAMES.iter().copied().find(|n| *n == name)?;
    let args: Vec<OsString> = argv.collect();
    let strs: Option<Vec<String>> = args.iter().map(|a| a.to_str().map(str::to_owned)).collect();
    let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
    if let Some(Plan::Ask(req, cwd_file)) = strs.map(|s| plan::plan(prog, &s, &cwd, &read_env())) {
        match ask(&req) {
            Ok(Some((status, dir))) => {
                if let (Some(f), Some(d)) = (cwd_file, dir) {
                    let _ = std::fs::write(f, d);
                }
                return Some(status);
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("{prog}: valerie went away ({e})");
                return Some(1);
            }
        }
    }
    Some(exec_real(prog, &args))
}

fn read_env() -> Env {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let ssh = ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"];
    Env {
        sock: var(SOCK_ENV).is_some(),
        session: var("TMUX_PANE").and_then(|p| session_of(&p)),
        ssh: ssh.iter().any(|k| var(k).is_some()),
        in_nvim: var("NVIM").is_some(),
        ttys: std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
    }
}

/// The tmux session of the shell's pane (the shim inherits the pane's `TMUX`).
pub fn session_of(pane: &str) -> Option<String> {
    let out = Command::new("tmux")
        .args(["display-message", "-p", "-t", pane, "#{session_name}"])
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !name.is_empty()).then_some(name)
}

/// Where the app may listen: the socket this shell was given, then the others beside it. A shell
/// outlives the app that started it, and an app that starts while another still runs listens on a
/// socket of its own (`setup::serve`), so the given one may be dead or another app's.
pub fn socks(given: &str) -> Vec<PathBuf> {
    let given = PathBuf::from(given);
    let beside = given.parent().and_then(|d| std::fs::read_dir(d).ok());
    let mut more: Vec<PathBuf> = (beside.into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| *p != given && super::setup::is_sock(p))
        .collect();
    more.sort();
    more.insert(0, given);
    more
}

/// `Ok(None)`: no app listening has this terminal, so nothing opened.
pub fn ask(req: &Request) -> std::io::Result<Option<(i32, Option<String>)>> {
    let given = std::env::var(SOCK_ENV).unwrap_or_default();
    ask_each(&given, req, None).unwrap_or(Ok(None))
}

/// [`ask`] for a request the app answers at once (`valerie cd`): no app listening is an error, and so
/// is no answer within `wait` (a socket nothing answers on never hangs the shell).
pub fn ask_within(
    given: &str,
    req: &Request,
    wait: std::time::Duration,
) -> std::io::Result<Option<(i32, Option<String>)>> {
    ask_each(given, req, Some(wait)).unwrap_or_else(Err)
}

type Answer = std::io::Result<Option<(i32, Option<String>)>>;

/// The first app that takes the request, else a refusal; `Err`: nothing listens (why, for the
/// given socket).
fn ask_each(
    given: &str,
    req: &Request,
    wait: Option<std::time::Duration>,
) -> Result<Answer, std::io::Error> {
    let (mut heard, mut why) = (false, None);
    for sock in socks(given) {
        let s = match UnixStream::connect(&sock) {
            Ok(s) => s,
            Err(e) => {
                why.get_or_insert(e);
                continue;
            }
        };
        heard = true;
        s.set_read_timeout(wait).and(s.set_write_timeout(wait))?;
        match answered(s, req) {
            Ok(None) => {}
            done => return Ok(done),
        }
    }
    match why {
        Some(e) if !heard => Err(e),
        _ => Ok(Ok(None)),
    }
}

fn answered(mut s: UnixStream, req: &Request) -> Answer {
    s.write_all(format!("{}\n", req.to_json()).as_bytes())?;
    let mut line = String::new();
    if BufReader::new(&s).read_line(&mut line)? == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "closed",
        ));
    }
    Ok(plan::answer(line.trim()))
}

/// Execs the program of that name found on PATH after the shims' folder.
fn exec_real(prog: &str, args: &[OsString]) -> i32 {
    let shims = std::env::var_os(BIN_ENV).map(PathBuf::from);
    let me = std::env::current_exe().ok();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&path)
        .filter(|d| Some(d) != shims.as_ref())
        .map(|d| d.join(prog))
        .filter(|p| p.is_file())
        .find(|p| p.canonicalize().ok() != me);
    let Some(real) = found else {
        eprintln!("{prog}: not found on PATH");
        return 127;
    };
    let err = Command::new(real).arg0(prog).args(args).exec();
    eprintln!("{prog}: {err}");
    126
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_finds_the_app_after_its_own_socket_died() {
        let dir = std::env::temp_dir().join(format!("valerie-socks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "valerie-open.sock",
            "valerie-open-7.sock",
            "bus",
            "valerie.log",
        ] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        let at = |f: &str| dir.join(f);
        let gone = at("valerie-open-9.sock");
        assert_eq!(
            socks(gone.to_str().unwrap()),
            [
                gone.clone(),
                at("valerie-open-7.sock"),
                at("valerie-open.sock")
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
