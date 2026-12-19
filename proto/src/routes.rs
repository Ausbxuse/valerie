//! Every route's path, and the paths built from them for one agent, file, device or host.

pub const AGENTS: &str = "/agents";
pub const STREAM: &str = "/agents/{pid}/stream";
/// `POST {text}` (`Send`): types the message; 204 once it is in the transcript.
pub const SEND: &str = "/agents/{pid}/send";
/// `POST` an image's raw bytes: 200 with the absolute path the server kept it at.
pub const IMAGES: &str = "/agents/{pid}/images";
/// `GET`: an image kept for the agent (`images::image_name`).
pub const IMAGE: &str = "/agents/{pid}/images/{name}";
/// `GET` (SSE): `Todos` on connect and on every change of Home.md.
pub const TODOS: &str = "/todos";
/// `POST` (`TodoOp`): 200 with the `TodoOp` that undoes it; 409 when the line changed.
pub const TODO_OP: &str = "/todos/op";
/// `GET`: Home.md's kept versions (`Vec<Version>`), newest first.
pub const TODO_HISTORY: &str = "/todos/history";
/// `POST` (`Restore`): puts a kept version back; 204.
pub const TODO_RESTORE: &str = "/todos/restore";
/// `GET ?path=` (a note's path, absolute or from the vault's root): `vault::Backlinks`.
pub const BACKLINKS: &str = "/vault/backlinks";
/// `POST {key, text}` (`Answer`): types the choice; 200 with the question on screen after it
/// (`Option<Ask>`), or 409 when the agent isn't asking.
pub const ANSWER: &str = "/agents/{pid}/answer";
/// `POST` (`Edit`): rewinds to an earlier prompt and sends the new words there; 204 once sent.
pub const EDIT: &str = "/agents/{pid}/edit";
/// `POST` (`Hunk`): the hunk's new text put back to its old text in the file on the agent's
/// machine; 204, or 409 with the reason when the file no longer holds the new text.
pub const REVERT: &str = "/agents/{pid}/revert";
/// `POST` (`Hunk`), read-only: the 1-based line where the hunk's first change now stands
/// in the file on the agent's machine; 404 when its new text is not there.
pub const LINE: &str = "/agents/{pid}/line";
/// `POST`, no body: Escape in the agent's pane (Claude Code's interrupt); 204.
pub const INTERRUPT: &str = "/agents/{pid}/interrupt";
/// `POST` (`Rename`): names the agent's tmux window (iter-864 `prefix ,`); 204, 409 when it
/// isn't in tmux.
pub const RENAME: &str = "/agents/{pid}/rename";
/// `POST` (`Move`): the agent's tmux window just before or after another agent's; 204, 409
/// when the two are not in one tmux session.
pub const MOVE: &str = "/agents/{pid}/move";
/// `GET`: `PaneAt`, the agent's tmux pane; 409 when it isn't in tmux.
pub const PANE: &str = "/agents/{pid}/pane";
/// `GET`: `terminal::Terminal`, the pane as it looks (the phone's terminal view); 409 when it
/// isn't in tmux. `POST KEYS` (`terminal::Keys`): typed into it; 204, 400 for a key it can't type.
pub const TERMINAL: &str = "/agents/{pid}/terminal";
pub const KEYS: &str = "/agents/{pid}/keys";
/// `GET`: `launch::Projects`, the folders a new agent can start in.
pub const PROJECTS: &str = "/projects";
/// `POST` (`launch::Launch`): 200 with `launch::Launched`; 400 when the task is incomplete.
pub const LAUNCH: &str = "/launch";
/// `GET` (`?q=` words to find): 200 with `past::Pasts`, the past sessions newest first.
pub const PAST: &str = "/past";
/// `GET`: 200 with `past::Preview`; 404 for an unknown session.
pub const PAST_ONE: &str = "/past/{session}";
/// `GET ?shown=N` (the last N messages are held) or `?before=I` (its place): `past::Earlier`,
/// the page before them; 404 for an unknown agent or one without a transcript.
pub const EARLIER: &str = "/agents/{pid}/earlier";
/// `GET ?path=` (absolute), read-only: a file on the agents' machine for a viewer or a remote
/// reply's media; one `Range: bytes=` part answers 206 at any size (416 outside the file), a
/// whole file 413 over `FILE_MAX`; 404 when missing, 409 for a folder.
pub const FILE: &str = "/file";
/// `GET ?path=` (SSE): `ShellOutput`, the end of a background shell's output file (a
/// `Tool::output_file`) on connect and as it grows; silent for any other file.
pub const SHELL_OUTPUT: &str = "/shells/output";
/// The largest file `FILE` hands over.
pub const FILE_MAX: u64 = 64 * 1024 * 1024;
/// `POST` (`sync::SyncRequest`): 200 with `sync::SyncResponse`; 400 `{error}` for a bad one.
pub const SYNC: &str = "/sync";
/// `GET`: `sync::TrashList`, newest first.
pub const TRASH: &str = "/trash";
/// `POST` (`sync::TrashName`): `restore` answers `sync::Restored`; `delete` (the phone's
/// Trash screen, after the user confirms) `{ok}`.
pub const TRASH_ACTION: &str = "/trash/{action}";
/// `GET`: `sync::Stamp`.
pub const VAULT_STAMP: &str = "/vault/stamp";
/// `GET ?since=&seconds=`: `sync::Waited` once the token differs from `since` (or at the end):
/// the phone's quick notifications (vault, app, agents' questions and finishes, valkrie-sync's).
pub const WAIT: &str = "/wait";
/// `GET` (SSE): `Stamp` on connect, then `Vault` on each change of the vault.
pub const EVENTS: &str = "/events";
/// `GET`: `sync::Syncthing`; `POST /syncthing/rescan` (`sync::Rescan`): 204, 502 when it fails.
pub const SYNCTHING: &str = "/syncthing";
pub const SYNCTHING_RESCAN: &str = "/syncthing/rescan";
/// `GET`: `sync::Release`, 404 when none is published; `APP_APK` downloads it.
pub const APP_LATEST: &str = "/app/latest";
pub const APP_APK: &str = "/app/valkrie.apk";
/// `GET`: the page a phone installs valerie mobile from; its `sync::Release`; its APK.
pub const MOBILE: &str = "/app";
pub const MOBILE_LATEST: &str = "/app/valerie.json";
pub const MOBILE_APK: &str = "/app/valerie.apk";
/// `GET`: every `transfer::Device`.
pub const DEVICES: &str = "/devices";
/// `POST` (`transfer::NewTransfer`): `transfer::Sent`; 404 with the reason for an unknown device.
pub const TRANSFERS: &str = "/transfers";
/// `GET`: the `transfer::Transfer`. `PUT ?offset=`: the file's bytes from there to its end; 409
/// with the `Transfer` when the hub has more or less. `DELETE`: taken by its device; 204.
pub const TRANSFER: &str = "/transfers/{id}";
/// `GET ?offset=`: the file's bytes from there on.
pub const TRANSFER_DATA: &str = "/transfers/{id}/data";
/// `GET ?device=&os=` (SSE): `Inbox` on connect and on each change; asking makes the device known.
pub const INBOX: &str = "/inbox";
/// `GET` (`clip::Clip`, 404 when empty), `POST` (`clip::NewClip`): the shared clipboard.
pub const CLIP: &str = "/clip";
/// `GET` (SSE): `Clip` each time a clip is set.
pub const CLIP_STREAM: &str = "/clip/stream";
/// Any route above, on the machine `host`: the hub passes it to that machine's server.
pub const HOSTED: &str = "/hosts/{host}/{*rest}";

/// `path` on the machine `host`; the bare path for an agent without one (an older server).
pub fn on(host: &str, path: &str) -> String {
    if host.is_empty() {
        path.to_owned()
    } else {
        format!("/hosts/{host}{path}")
    }
}
/// `GET` (SSE): `Status` on connect and on each change.
pub const STATUS: &str = "/status";
/// `POST` (`status::Seen`): the user opened the agent; 204.
pub const SEEN: &str = "/seen";
/// `POST` (`status::Seen`): the agent's last finish is unread again; 204, 404 for another host.
pub const UNSEEN: &str = "/unseen";

pub fn stream(pid: u32) -> String {
    format!("/agents/{pid}/stream")
}

pub fn send(pid: u32) -> String {
    format!("/agents/{pid}/send")
}

pub fn images(pid: u32) -> String {
    format!("/agents/{pid}/images")
}

pub fn image(pid: u32, name: &str) -> String {
    format!("/agents/{pid}/images/{name}")
}

pub fn answer(pid: u32) -> String {
    format!("/agents/{pid}/answer")
}

pub fn interrupt(pid: u32) -> String {
    format!("/agents/{pid}/interrupt")
}

pub fn edit(pid: u32) -> String {
    format!("/agents/{pid}/edit")
}

pub fn revert(pid: u32) -> String {
    format!("/agents/{pid}/revert")
}

pub fn line(pid: u32) -> String {
    format!("/agents/{pid}/line")
}

pub fn rename(pid: u32) -> String {
    format!("/agents/{pid}/rename")
}

pub fn move_window(pid: u32) -> String {
    format!("/agents/{pid}/move")
}

pub fn pane(pid: u32) -> String {
    format!("/agents/{pid}/pane")
}

/// `GET`: the agent's `models::ModelSettings` from its `/model` picker; `POST`
/// (`models::ModelChange`): switch them for this session, then the settings it confirms.
pub const MODEL: &str = "/agents/{pid}/model";

pub fn model(pid: u32) -> String {
    format!("/agents/{pid}/model")
}

pub fn transfer(id: &str) -> String {
    format!("/transfers/{id}")
}

/// `INBOX` of the device `name` running `os`.
pub fn inbox(name: &str, os: &str) -> String {
    format!("{INBOX}?device={}&os={}", encoded(name), encoded(os))
}

/// `FILE` for `path`.
pub fn file(path: &str) -> String {
    format!("{FILE}?path={}", encoded(path))
}

/// `SHELL_OUTPUT` for the output file at `path`.
pub fn shell_output(path: &str) -> String {
    format!("{SHELL_OUTPUT}?path={}", encoded(path))
}

/// Percent-encoded for a query; slashes stay.
fn encoded(text: &str) -> String {
    let mut q = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                q.push(b as char)
            }
            _ => q.push_str(&format!("%{b:02X}")),
        }
    }
    q
}

/// `BACKLINKS` for the note at `path`, its query encoded as `file`'s.
pub fn backlinks(path: &str) -> String {
    format!("{BACKLINKS}{}", &file(path)[FILE.len()..])
}
