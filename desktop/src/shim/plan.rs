//! What a shim (`nvim`, `vim`, `vi`, `yazi`) does with its arguments: ask the app for its view in the terminal's place, or run the real program (no socket, ssh, inside nvim, no tty, a flag it doesn't know).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// What the shim asks the app for (one JSON line).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    /// `nvim` (also vim, vi) or `yazi`.
    pub prog: String,
    /// The terminal session the shell runs in (`term-N`).
    pub session: String,
    pub cwd: String,
    /// nvim: absolute paths; none is an empty buffer.
    pub files: Vec<String>,
    /// nvim `+N`: the line the first file opens at.
    pub line: Option<u32>,
    /// yazi: where it starts.
    pub dir: Option<String>,
}

impl Request {
    pub fn to_json(&self) -> String {
        let r = self;
        json!({"prog": r.prog, "session": r.session, "cwd": r.cwd, "files": r.files, "line": r.line, "dir": r.dir})
            .to_string()
    }

    pub fn from_json(s: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(s).ok()?;
        let st = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let files = v.get("files").and_then(Value::as_array).map(|a| {
            let names = a.iter().filter_map(Value::as_str);
            names.map(str::to_owned).collect()
        });
        Some(Request {
            prog: st("prog")?,
            session: st("session")?,
            cwd: st("cwd").unwrap_or_default(),
            files: files.unwrap_or_default(),
            line: (v.get("line").and_then(Value::as_u64)).and_then(|n| n.try_into().ok()),
            dir: st("dir"),
        })
    }
}

/// The app's answer line: refused (`ok: false`), or done once the view closed.
pub fn done_json(status: i32, cwd: Option<&str>) -> String {
    json!({"ok": true, "status": status, "cwd": cwd}).to_string()
}

pub fn refused_json() -> String {
    json!({"ok": false}).to_string()
}

/// The answer read back: `None` refused, else the status and the last folder.
pub fn answer(line: &str) -> Option<(i32, Option<String>)> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v.get("ok").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let status = v.get("status").and_then(Value::as_i64).unwrap_or(0);
    let cwd = v.get("cwd").and_then(Value::as_str).map(str::to_owned);
    Some((i32::try_from(status).unwrap_or(1), cwd))
}

#[derive(Debug, PartialEq)]
pub enum Plan {
    /// Ask the app (yazi: and where `--cwd-file` wants the last folder).
    Ask(Request, Option<PathBuf>),
    /// Run the real program.
    Real,
}

/// What the decision depends on, read from the process's environment.
#[derive(Debug, Default)]
pub struct Env {
    pub sock: bool,
    pub session: Option<String>,
    pub ssh: bool,
    pub in_nvim: bool,
    pub ttys: bool,
}

/// Decides from the program's name, its arguments and the environment.
pub fn plan(prog: &str, args: &[String], cwd: &Path, env: &Env) -> Plan {
    if !env.sock || env.ssh || env.in_nvim || !env.ttys {
        return Plan::Real;
    }
    let Some(session) = env.session.clone() else {
        return Plan::Real;
    };
    let abs = |a: &str| cwd.join(a).to_string_lossy().into_owned();
    let mut req = Request {
        prog: if prog == "yazi" { "yazi" } else { "nvim" }.into(),
        session,
        cwd: cwd.to_string_lossy().into_owned(),
        ..Request::default()
    };
    if prog == "yazi" {
        let mut cwd_file = None;
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(f) = a.strip_prefix("--cwd-file=") {
                cwd_file = Some(PathBuf::from(abs(f)));
            } else if a == "--cwd-file" {
                let Some(f) = it.next() else {
                    return Plan::Real;
                };
                cwd_file = Some(PathBuf::from(abs(f)));
            } else if a.starts_with('-') || req.dir.is_some() {
                return Plan::Real;
            } else {
                req.dir = Some(abs(a));
            }
        }
        return Plan::Ask(req, cwd_file);
    }
    let mut files_only = false;
    for a in args {
        let line = a.strip_prefix('+').and_then(|n| n.parse().ok());
        if files_only || !a.starts_with(['-', '+']) {
            req.files.push(abs(a));
        } else if a == "--" {
            files_only = true;
        } else if line.is_some() {
            req.line = line;
        } else {
            return Plan::Real;
        }
    }
    Plan::Ask(req, None)
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
