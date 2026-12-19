//! The app's side of the shims: the binary linked as nvim/vim/vi/yazi and a zsh start-up (sourcing the user's own files) under the state dir, the socket the shims ask on, and the variables each terminal session gets.

use std::io::{BufRead, BufReader};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::plan::Request;
use super::{BIN_ENV, NAMES, SOCK_ENV};

/// A shim's request and the connection its answer goes back on.
pub struct Incoming {
    pub req: Request,
    pub conn: UnixStream,
}

struct Served {
    env: Vec<(String, String)>,
    rx: async_channel::Receiver<Incoming>,
}

static SERVED: OnceLock<Option<Served>> = OnceLock::new();

fn served() -> Option<&'static Served> {
    SERVED
        .get_or_init(|| {
            serve()
                .inspect_err(|e| eprintln!("valerie: no shell shims: {e}"))
                .ok()
        })
        .as_ref()
}

/// The `-e NAME=VALUE` arguments that give a new terminal session the shims.
pub fn session_args() -> Vec<String> {
    let env = served().map(|s| s.env.as_slice()).unwrap_or_default();
    env.iter()
        .flat_map(|(k, v)| ["-e".to_owned(), format!("{k}={v}")])
        .collect()
}

/// The shims' requests, as they arrive.
pub fn requests() -> Option<async_channel::Receiver<Incoming>> {
    served().map(|s| s.rx.clone())
}

/// The zsh start-up (ghostty's way): `ZDOTDIR` points here and each file runs the user's own
/// from their `ZDOTDIR` (or home); after their `.zshrc` the shims go first on PATH and become
/// the editor.
const ZSH: &[(&str, &str)] = &[
    (".zshenv", include_str!("zsh/zshenv")),
    (".zprofile", include_str!("zsh/zprofile")),
    (".zshrc", include_str!("zsh/zshrc")),
    (".zlogin", include_str!("zsh/zlogin")),
];

fn serve() -> std::io::Result<Served> {
    let root = state_dir().join("shim");
    let (bin, zsh) = (root.join("bin"), root.join("zsh"));
    std::fs::create_dir_all(&bin)?;
    std::fs::create_dir_all(&zsh)?;
    let me = std::env::current_exe()?;
    for name in NAMES {
        link(&me, &bin.join(name))?;
    }
    // `valerie cd` in the terminals reaches this app (cli/cd.rs)
    link(&me, &bin.join("valerie"))?;
    for (name, text) in ZSH {
        std::fs::write(zsh.join(name), text)?;
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(|| root.clone(), PathBuf::from);
    let mut sock = dir.join("valerie-open.sock");
    if UnixStream::connect(&sock).is_ok() {
        sock = dir.join(format!("valerie-open-{}.sock", std::process::id()));
    }
    sweep(&dir);
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock)?;
    let (tx, rx) = async_channel::unbounded();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let mut line = String::new();
            let Ok(read) = conn.try_clone() else { continue };
            if BufReader::new(read).read_line(&mut line).is_err() {
                continue;
            }
            let Some(req) = Request::from_json(line.trim()) else {
                continue;
            };
            if tx.send_blocking(Incoming { req, conn }).is_err() {
                return;
            }
        }
    });
    let user_zdot = std::env::var("ZDOTDIR").unwrap_or_default();
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let env = [
        (SOCK_ENV, s(&sock)),
        (BIN_ENV, s(&bin)),
        ("ZDOTDIR", s(&zsh)),
        ("VALERIE_ZDOTDIR", user_zdot),
    ];
    let env = env.map(|(k, v)| (k.to_owned(), v)).to_vec();
    Ok(Served { env, rx })
}

/// Whether `p` is named as an app's socket.
pub fn is_sock(p: &Path) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    name.starts_with("valerie-open") && name.ends_with(".sock")
}

/// Removes the sockets of apps that are gone (nothing listens).
fn sweep(dir: &Path) {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for p in all.map(|e| e.path()).filter(|p| is_sock(p)) {
        let gone = UnixStream::connect(&p)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused);
        if gone {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// Points `link` at `target`, replacing an older link atomically.
fn link(target: &Path, link: &Path) -> std::io::Result<()> {
    if std::fs::read_link(link).ok().as_deref() == Some(target) {
        return Ok(());
    }
    let tmp = link.with_extension(format!("{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    std::os::unix::fs::symlink(target, &tmp)?;
    std::fs::rename(&tmp, link)
}

pub fn state_dir() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state");
    state.unwrap_or_else(home).join("valerie")
}
