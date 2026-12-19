//! The running Codex agents: `codex` processes in tmux (not its app-server, not `codex exec`),
//! each matched to the rollout it writes: the one its `resume` names, the one it holds open, or
//! the newest one started in its folder since it started.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use valerie_proto::launch::Runtime;

use crate::agents::list::Session;

/// One `codex` process in a tmux pane.
#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub cwd: String,
    /// The tmux server's socket and the pane ("%3").
    pub socket: String,
    pub pane: String,
    /// When it started, in seconds since the epoch.
    pub started: u64,
    pub args: Vec<String>,
}

/// A rollout's first line: the thread's id and folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub id: String,
    pub cwd: String,
    /// Its last write, in seconds since the epoch.
    pub modified: u64,
}

/// Every Codex process in a tmux pane on `scope`'s server (any server for `None`).
pub fn procs(scope: Option<&str>) -> Vec<Proc> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found: Vec<Proc> = dir
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(process)
        .filter(|p| scope.map_or_else(|| users_own(&p.socket), |only| only == p.socket))
        .collect();
    // A wrapper that runs codex without exec'ing it: one agent per pane, the newest process.
    found.sort_by_key(|p| std::cmp::Reverse((p.started, p.pid)));
    let mut seen = Vec::new();
    found.retain(|p| {
        let first = !seen.contains(&p.pane);
        seen.push(p.pane.clone());
        first
    });
    found
}

/// A tmux server in tmux's own folder (`tmux-<uid>/`): one started with `-S` elsewhere is
/// private (a demo world's stand-ins showed in the user's list).
fn users_own(socket: &str) -> bool {
    let dir = Path::new(socket).parent().and_then(Path::file_name);
    dir.and_then(|d| d.to_str())
        .is_some_and(|d| d.starts_with("tmux-"))
}

fn process(pid: u32) -> Option<Proc> {
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    if comm.trim_end() != "codex" {
        return None;
    }
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<String> = cmdline
        .split(|&b| b == 0)
        .skip(1)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    let headless = args
        .first()
        .is_some_and(|a| a == "exec" || a == "app-server");
    if headless || args.iter().any(|a| a == "app-server") {
        return None;
    }
    let environ = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let var = |name: &[u8]| {
        environ.split(|&b| b == 0).find_map(|v| {
            let rest = v.strip_prefix(name)?.strip_prefix(b"=")?;
            Some(String::from_utf8_lossy(rest).into_owned())
        })
    };
    let pane = var(b"TMUX_PANE").filter(|p| p.starts_with('%'))?;
    let socket = var(b"TMUX")?.split(',').next()?.to_owned();
    let socket = std::fs::canonicalize(&socket).map_or(socket, |p| p.display().to_string());
    let cwd = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    Some(Proc {
        pid,
        cwd: cwd.display().to_string(),
        socket,
        pane,
        started: crate::started::started(pid)?,
        args,
    })
}

/// The agents these processes are, each with its rollout when one is found.
pub fn sessions(procs: &[Proc], heads: &HashMap<PathBuf, Head>) -> Vec<Session> {
    let mut taken: Vec<PathBuf> = Vec::new();
    let mut out = Vec::new();
    for p in procs {
        let rollout = rollout_of(p, heads, &taken);
        taken.extend(rollout.clone());
        let id = rollout
            .as_ref()
            .map(|r| heads[r].id.clone())
            .unwrap_or_default();
        let session = Session {
            pid: p.pid,
            session_id: id,
            cwd: p.cwd.clone(),
            name: String::new(),
            status: String::new(),
            status_updated_at: 0,
            tmux: p.pane.clone(),
            socket: p.socket.clone(),
            last: Vec::new(),
            shells: 0,
            runtime: Runtime::Codex,
            rollout,
        };
        out.push(session);
    }
    out
}

fn rollout_of(p: &Proc, heads: &HashMap<PathBuf, Head>, taken: &[PathBuf]) -> Option<PathBuf> {
    let free = |path: &&PathBuf| !taken.contains(path);
    let resumed = p.args.iter().skip_while(|a| *a != "resume").nth(1);
    if let Some(id) = resumed {
        let named = heads.iter().find(|(path, h)| &h.id == id && free(path));
        return named.map(|(path, _)| path.clone());
    }
    let open = open_rollout(p.pid).filter(|path| heads.contains_key(path));
    if let Some(path) = open.filter(|path| free(&path)) {
        return Some(path);
    }
    heads
        .iter()
        .filter(|(path, h)| free(path) && h.cwd == p.cwd && h.modified >= p.started)
        .max_by_key(|(path, h)| (h.modified, (*path).clone()))
        .map(|(path, _)| path.clone())
}

/// The rollout the process holds open (Codex before its app-server daemon wrote it itself).
fn open_rollout(pid: u32) -> Option<PathBuf> {
    let fds = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    fds.flatten()
        .filter_map(|fd| std::fs::read_link(fd.path()).ok())
        .find(|target| is_rollout(target))
}

pub fn is_rollout(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.starts_with("rollout-") && name.ends_with(".jsonl")
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
