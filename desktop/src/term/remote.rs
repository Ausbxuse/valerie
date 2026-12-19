//! Another machine's tmux reached over ssh (one shared connection per host): a window's terminals on its host (each column its own window in `main-terms` on that host's default server, never `main`) and the ssh an agent's mirrored pane rides.

use std::process::Command;

use gpui::{Context, Window};

use super::control::quote;
use super::link::Link;
use super::session::Session;
use super::view::TermView;

/// The session a window's terminals live in on its host (iter-864 `terms_session`: his `main`
/// paired with `main-terms`). Each column is its own window there, seen through its own grouped
/// session `main-terms-N`: never the user's `main`, where his agents and LESLEY run.
pub const TERMS: &str = "main-terms";

/// ssh's options: never a prompt, keep-alives, and one master connection per host (kept ten
/// minutes) that every link rides on.
fn ssh_opts() -> Vec<String> {
    let dir = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/tmp".into());
    let opts = [
        "BatchMode=yes".to_string(),
        "ConnectTimeout=10".into(),
        "ServerAliveInterval=10".into(),
        "ServerAliveCountMax=3".into(),
        "ControlMaster=auto".into(),
        format!("ControlPath={dir}/valerie-ssh-%C"),
        "ControlPersist=10m".into(),
    ];
    opts.into_iter().flat_map(|o| ["-o".into(), o]).collect()
}

/// The ssh command remote shells run: VALERIE_TERM_SSH, else config.toml's `[terminal] ssh`
/// (it may carry its own arguments, `ssh -F /etc/ssh/work`), else `ssh`; read at each connection.
fn ssh() -> Command {
    let env = std::env::var("VALERIE_TERM_SSH")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let spec = env.or_else(|| crate::config::raw("terminal", "ssh"));
    let spec = spec.unwrap_or_else(|| "ssh".into());
    let mut words = spec.split_whitespace();
    let mut cmd = Command::new(words.next().unwrap_or("ssh"));
    cmd.args(words);
    cmd
}

/// `words` run on `host` through ssh, each quoted for the remote shell.
pub fn over_ssh(host: &str, words: &[String]) -> Command {
    line_over_ssh(host, &line(words))
}

/// A shell line run on `host` through ssh.
pub fn line_over_ssh(host: &str, line: &str) -> Command {
    let mut cmd = ssh();
    cmd.arg("-T").args(ssh_opts());
    cmd.args([host, "--", line]);
    cmd
}

/// Which of `paths` exist on `host`: one ssh call over the shared connection for them all, one
/// answer per path in order; all no when the host can't be asked.
pub fn exist_on(host: &str, paths: &[std::path::PathBuf]) -> Vec<bool> {
    if paths.is_empty() {
        return Vec::new();
    }
    let script = "for p; do if [ -e \"$p\" ]; then echo 1; else echo 0; fi; done";
    let mut words: Vec<String> = vec!["sh".into(), "-c".into(), script.into(), "_".into()];
    words.extend(paths.iter().map(|p| p.to_string_lossy().into_owned()));
    let out = over_ssh(host, &words).output().ok();
    let said = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let answers: Vec<bool> = said.unwrap_or_default().lines().map(|l| l == "1").collect();
    match answers.len() == paths.len() {
        true => answers,
        false => vec![false; paths.len()],
    }
}

/// The words quoted for a shell, joined.
fn line(words: &[String]) -> String {
    let quoted: Vec<String> = words.iter().map(|w| quote(w)).collect();
    quoted.join(" ")
}

/// The tmux server a window's shell uses on its host: the default one (the user's own), or the
/// socket `VALERIE_TERM_TMUX_SOCKET` names (tests and the demo point it at a private tmux).
pub fn server() -> Vec<String> {
    let sock = std::env::var("VALERIE_TERM_TMUX_SOCKET").unwrap_or_default();
    socket_args(sock.trim())
}

fn socket_args(sock: &str) -> Vec<String> {
    if sock.is_empty() {
        return Vec::new();
    }
    vec!["-S".into(), sock.into()]
}

/// The remote shell line for column `n`'s terminal: `TERMS` made when missing, the column's
/// grouped session `main-terms-N` made with a new window of its own (in `cwd`, an absolute path
/// only: anything else would be read against wherever ssh lands), then attached in control mode.
/// A `fresh` column never attaches to a `main-terms-N` already there (another window's shell):
/// making it fails instead; only a restored column reattaches to its own.
pub fn shell_line(server: &[String], n: usize, cwd: Option<&str>, fresh: bool) -> String {
    let own = format!("{TERMS}-{n}");
    let tmux = |words: &[&str]| {
        let mut all = vec!["tmux".to_string()];
        all.extend(server.iter().cloned());
        all.extend(words.iter().map(|w| w.to_string()));
        line(&all)
    };
    let dir: Vec<&str> = match cwd.map(str::trim).filter(|d| d.starts_with('/')) {
        Some(d) => vec!["-c", d],
        None => Vec::new(),
    };
    let (exact, own_exact, own_win) = (format!("={TERMS}"), format!("={own}"), format!("={own}:"));
    let base = [&["new-session", "-d", "-s", TERMS][..], &dir].concat();
    let group = [
        "new-session",
        "-d",
        "-s",
        &own,
        "-t",
        &exact,
        ";",
        "new-window",
        "-t",
        &own_win,
    ];
    let made = tmux(&[&group[..], &dir].concat());
    let own_ready = match fresh {
        true => format!("{made} &&"),
        false => format!(
            "{{ {} 2>/dev/null || {made}; }};",
            tmux(&["has-session", "-t", &own_exact])
        ),
    };
    format!(
        "{} 2>/dev/null || {}; {own_ready} exec {}",
        tmux(&["has-session", "-t", &exact]),
        tmux(&base),
        tmux(&["-C", "attach-session", "-t", &own_exact]),
    )
}

/// The `main-terms-N` numbers whose sessions exist on `host` (one ssh call over the shared
/// connection): a new column takes none of them; none when the host can't be asked.
pub fn taken_on(host: &str) -> Vec<usize> {
    let mut words = vec!["tmux".to_string()];
    words.extend(server());
    words.extend(["list-sessions", "-F", "#{session_name}"].map(String::from));
    let out = over_ssh(alias(host), &words).output().ok();
    let list = out.map_or_else(String::new, |o| String::from_utf8_lossy(&o.stdout).into());
    numbered(&list, TERMS)
}

/// `list-sessions` names to the numbers of the `PREFIX-N` sessions.
pub fn numbered(list: &str, prefix: &str) -> Vec<usize> {
    let number = |l: &str| l.strip_prefix(prefix)?.strip_prefix('-')?.parse().ok();
    list.lines().filter_map(number).collect()
}

/// The ssh alias of a server's host name: its short name, as the old hub's fallback (the
/// user's `~/.ssh/config` and the tailnet both answer to it); an address stays whole.
pub fn alias(host: &str) -> &str {
    let at = host.rsplit_once('@').map_or(host, |x| x.1);
    if at.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    host.split('.').next().unwrap_or(host)
}

impl TermView {
    /// Column `n`'s shell on `host` (its own window in `TERMS` there, over ssh): a `fresh` one made in
    /// `cwd`, a restored one reattached; its
    /// folder's git state isn't followed (the folder is on that machine).
    pub fn remote(
        host: &str,
        (n, fresh): (usize, bool),
        cwd: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let linked = Link::remote(host, n, cwd, fresh);
        let mut view = Self::build(linked, Session::theirs(), window, cx);
        view.here.host = Some(host.to_string());
        view
    }

    /// The machine the pane is on, when not this one.
    pub fn host(&self) -> Option<&str> {
        self.here.host.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_never_attaches_to_the_users_main_session() {
        for (sock, cwd) in [
            ("", None),
            ("/tmp/d/tmux", Some("/w/x")),
            ("", Some("main")),
        ] {
            let line = shell_line(&socket_args(sock), 3, cwd, false);
            for w in ["'main'", "'=main'", "'=main:'", "'main:'"] {
                assert!(!line.contains(w), "{line} names {w}");
            }
            assert!(
                line.ends_with("'-C' 'attach-session' '-t' '=main-terms-3'"),
                "{line}"
            );
            assert!(
                line.contains("'new-window' '-t' '=main-terms-3:'"),
                "{line}"
            );
        }
    }

    #[test]
    fn the_socket_and_an_absolute_folder_reach_every_tmux() {
        let line = shell_line(&socket_args("/tmp/d/tmux"), 1, Some("/w/x"), false);
        assert_eq!(
            line.matches("'tmux' '-S' '/tmp/d/tmux'").count(),
            5,
            "{line}"
        );
        assert_eq!(line.matches("'-c' '/w/x'").count(), 2, "{line}");
        assert!(!shell_line(&[], 1, Some("~/x"), true).contains("'-c'"));
    }

    #[test]
    fn a_fresh_column_makes_its_own_window_or_nothing() {
        let line = shell_line(&[], 2, Some("/w/busy"), true);
        assert!(
            !line.contains("'has-session' '-t' '=main-terms-2'"),
            "{line}"
        );
        assert!(
            line.contains("'new-window' '-t' '=main-terms-2:' '-c' '/w/busy' && exec"),
            "{line}"
        );
        let again = shell_line(&[], 2, Some("/w/busy"), false);
        assert!(
            again.contains("'has-session' '-t' '=main-terms-2'"),
            "{again}"
        );
    }

    #[test]
    fn taken_numbers_are_the_terms_sessions_only() {
        let list = "main\nmain-terms\nmain-terms-1\nmain-terms-4\nmain-terms-x\nterm-2\n";
        assert_eq!(numbered(list, TERMS), [1, 4]);
        assert_eq!(numbered(list, "term"), [2]);
    }

    #[test]
    fn ssh_line_quotes_every_word() {
        let cmd = over_ssh("hub1", &["tmux".into(), "-c".into(), "/a b".into()]);
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into()).collect();
        assert_eq!(args[0], "-T");
        assert_eq!(args[args.len() - 2..], ["--", "'tmux' '-c' '/a b'"]);
        assert!(args.contains(&"BatchMode=yes".to_string()));
    }

    #[test]
    fn alias_is_the_short_name() {
        assert_eq!(alias("hub1.tail.net"), "hub1");
        assert_eq!(alias("gpu-001"), "gpu-001");
        assert_eq!(alias("192.0.2.4"), "192.0.2.4");
        assert_eq!(alias("z@192.0.2.4"), "z@192.0.2.4");
    }
}
