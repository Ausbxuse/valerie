//! Starting a new agent: `GET /projects` lists the folders a task can start in (the user's
//! windowizer roots); `POST /launch` opens a window named after the project in tmux session
//! "main", running claude or codex there with the first prompt, and waits for Claude Code to
//! list it. The tmux server is `Config::tmux_socket`'s, or the user's default one.

use std::path::Path;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::launch::{Launch, Launched, Projects, Runtime};

use super::list::{Session, Sessions};
use super::tmux::run;
use crate::AppState;

/// The user's windowizer roots (nix-config modules/home/tmux/windowizer.sh), under `~`.
pub const ROOTS: [&str; 5] = [
    "src/public",
    "src/private",
    "src/school",
    "Research",
    "src/dev",
];
/// Every launched agent is a window of this session, as the old hub had it.
pub const SESSION: &str = "main";
/// How long Claude Code may take to write its session file.
const LISTED: Duration = Duration::from_secs(30);
const PROMPT_MAX: usize = 12_000;

type Refusal = (StatusCode, String);

/// Every root's folders (one level down, hidden ones left out), each root's sorted.
pub fn project_dirs(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for root in ROOTS {
        let Ok(entries) = std::fs::read_dir(home.join(root)) else {
            continue;
        };
        let mut dirs: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .map(|e| e.path().display().to_string())
            .collect();
        dirs.sort();
        out.extend(dirs);
    }
    out
}

/// `GET /projects`.
pub async fn projects() -> Json<Projects> {
    let home = std::env::var("HOME").unwrap_or_default();
    Json(Projects {
        host: crate::hosts::hostname(),
        dirs: project_dirs(Path::new(&home)),
    })
}

/// The window's name and the command it runs, or why the task can't start.
pub fn command(task: &Launch) -> Result<(String, Vec<String>), String> {
    let cwd = task.cwd.trim_end_matches('/');
    if !task.cwd.starts_with('/') || task.cwd.contains(['\n', '\r', '\0']) {
        return Err("the project must be an absolute folder".into());
    }
    let name = cwd.rsplit('/').next().filter(|n| !n.is_empty());
    let window = name.unwrap_or("agent").replace(['.', ':'], "_");
    if let Some(id) = &task.resume {
        let ok = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if id.is_empty() || !id.chars().all(ok) || task.runtime != Runtime::Claude {
            return Err("no such past session".into());
        }
        return Ok((
            window,
            ["claude", "--resume", id].map(String::from).to_vec(),
        ));
    }
    let prompt = task.prompt.trim();
    if prompt.is_empty() || prompt.len() > PROMPT_MAX || prompt.contains('\0') {
        return Err("give the new agent a task".into());
    }
    let argv = [task.runtime.command(), "--", prompt].map(String::from);
    Ok((window, argv.to_vec()))
}

/// `POST /launch`: 200 with where it runs; 400 for an incomplete task; 502 when tmux failed.
pub async fn launch(
    State(state): State<AppState>,
    Json(task): Json<Launch>,
) -> Result<Json<Launched>, Refusal> {
    let bad = |why: String| (StatusCode::BAD_REQUEST, why);
    let (window, argv) = command(&task).map_err(bad)?;
    if !Path::new(&task.cwd).is_dir() {
        return Err(bad(format!("{} is not a folder here", task.cwd)));
    }
    let socket = state.config.tmux_socket.as_deref();
    let target = format!("={SESSION}");
    let exists = run(socket, &["has-session", "-t", &target], None)
        .await
        .is_some();
    let place = match exists {
        true => ["new-window", "-d", "-t", &format!("{target}:")].map(String::from),
        false => ["new-session", "-d", "-s", SESSION].map(String::from),
    };
    let mut args: Vec<String> = place.to_vec();
    let format = "#{pane_id} #{socket_path}";
    args.extend(["-n", &window, "-c", &task.cwd, "-P", "-F", format].map(String::from));
    args.extend(argv);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = run(socket, &args, None).await;
    let out = out.ok_or((StatusCode::BAD_GATEWAY, "tmux failed".to_owned()))?;
    let (pane, server) = out.trim().split_once(' ').unwrap_or((out.trim(), ""));
    let server =
        std::fs::canonicalize(server).map_or(server.to_owned(), |p| p.display().to_string());
    let pid = match task.runtime {
        Runtime::Claude => listed(state.sessions.clone(), pane, &server).await,
        Runtime::Codex => None,
    };
    let pane = pane.to_owned();
    Ok(Json(Launched { pane, window, pid }))
}

/// The pid of the agent in `pane` of the tmux server at `socket`, once it is listed.
async fn listed(mut sessions: Sessions, pane: &str, socket: &str) -> Option<u32> {
    let find = |list: &[Session]| {
        let mine = |s: &&Session| s.pane() == Some(pane) && s.socket == socket;
        list.iter().find(mine).map(|s| s.pid)
    };
    let wait = async {
        loop {
            let found = find(&sessions.borrow_and_update());
            if found.is_some() {
                return found;
            }
            sessions.changed().await.ok()?;
        }
    };
    tokio::time::timeout(LISTED, wait).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(cwd: &str, prompt: &str) -> Launch {
        Launch {
            cwd: cwd.into(),
            runtime: Runtime::Codex,
            prompt: prompt.into(),
            resume: None,
        }
    }

    #[test]
    fn a_task_needs_an_absolute_folder_and_words() {
        let (window, argv) = command(&task("/home/u/src/public/valerie/", " -fix it ")).unwrap();
        assert_eq!(window, "valerie");
        assert_eq!(argv, ["codex", "--", "-fix it"]);
        assert_eq!(command(&task("/x/nix.conf", "go")).unwrap().0, "nix_conf");
        assert_eq!(command(&task("/", "go")).unwrap().0, "agent");
        let resume = |id: &str| Launch {
            runtime: Runtime::Claude,
            resume: Some(id.into()),
            ..task("/p/proj", "")
        };
        assert_eq!(
            command(&resume("ab-12")).unwrap().1,
            ["claude", "--resume", "ab-12"]
        );
        for id in ["", "a b", "-x;rm", "../x"] {
            let bad = id.contains([' ', ';', '.']) || id.is_empty();
            assert_eq!(command(&resume(id)).is_err(), bad, "{id:?}");
        }
        for (cwd, prompt) in [("src/x", "go"), ("/x\n", "go"), ("/x", "  "), ("", "go")] {
            assert!(command(&task(cwd, prompt)).is_err(), "{cwd:?} {prompt:?}");
        }
    }

    #[test]
    fn projects_are_the_roots_folders_without_hidden_ones() {
        let home = std::env::temp_dir().join(format!("valerie-launch-{}", std::process::id()));
        for d in [
            "src/public/b",
            "src/public/a",
            "src/public/.x",
            "Research/r",
            "src/y/z",
        ] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        std::fs::write(home.join("src/public/file"), "").unwrap();
        let got: Vec<String> = project_dirs(&home)
            .iter()
            .map(|d| d.strip_prefix(&home.display().to_string()).unwrap().into())
            .collect();
        assert_eq!(got, ["/src/public/a", "/src/public/b", "/Research/r"]);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
