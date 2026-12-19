//! The vault's sync with devices, its trash, its stamp and change stream, Syncthing's state and
//! the app releases handed to phones: wire types as valkrie's phone app already speaks them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// `POST /sync`: every file the device tracks, with the content of those it changed.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct SyncRequest {
    #[serde(default)]
    pub device: Option<String>,
    pub files: Vec<ClientFile>,
}

/// One file on the device: its hash at the last sync (`base`) and now (`local`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct ClientFile {
    pub path: String,
    pub base: Option<String>,
    pub local: Option<String>,
    /// Present when `local` differs from `base` and the file exists.
    #[serde(default)]
    pub content: Option<String>,
    /// `content` is base64 (pictures) rather than text.
    #[serde(default)]
    pub b64: bool,
    /// Changed, but held back to keep this request small: skipped this round.
    #[serde(default)]
    pub deferred: bool,
}

/// What the device must write, and its new bases.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct SyncResponse {
    /// Files the device must write (`hash` and `content` set) or remove (both `None`).
    pub changes: Vec<FileChange>,
    /// The new base hash of every path the device should track; `None`: forget it.
    pub bases: BTreeMap<String, Option<String>>,
    /// Conflict copies made in this sync.
    pub conflicts: Vec<String>,
    /// Files taken from the device.
    pub received: usize,
    /// Some changes were held back: sync again.
    #[serde(default)]
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct FileChange {
    pub path: String,
    pub hash: Option<String>,
    pub content: Option<String>,
    #[serde(default)]
    pub b64: bool,
}

/// A file in the vault's `.trash` (`GET /trash` answers `{"items": [...]}`).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct TrashItem {
    /// Its name in `.trash/` (unique).
    pub name: String,
    /// Where it was in the vault.
    pub from: String,
    pub size: u64,
    /// When it was trashed (Unix seconds).
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct TrashList {
    pub items: Vec<TrashItem>,
}

/// `POST /trash/restore` and `/trash/delete`: the trashed file's name.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct TrashName {
    pub name: String,
}

/// `POST /trash/restore`'s answer: where the file is back, from the vault's root.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Restored {
    pub restored: String,
}

/// The vault's stamp (it differs as soon as any file is written) and the app release offered
/// (its version code, 0 for none): `GET /vault/stamp`, and first on `GET /events`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Stamp {
    pub vault: String,
    pub app: u64,
}

/// `GET /wait?since=TOKEN&seconds=N`: answers when the token differs from `since`, or after N s.
/// The token follows the vault, the app offered, the agents' questions and unread finishes, and
/// valkrie-sync's own `/wait`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Waited {
    pub token: String,
    pub vault: String,
    pub app: u64,
    /// Agents' questions held back from the phone while a computer is in use (valkrie-sync's).
    #[serde(default)]
    pub held: Vec<String>,
}

/// Files changed in the vault (`GET /events`), hidden folders left out.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct VaultChanged {
    /// From the vault's root, at most 50.
    pub paths: Vec<String>,
    /// More changed than `paths` names.
    pub more: bool,
    /// The vault's stamp after the change.
    pub stamp: String,
    /// Home.md or Home.times among them.
    pub todos: bool,
}

/// An Android release the server hands out (`GET /app/latest`).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version_code: u64,
    pub version_name: String,
    pub size: u64,
    pub sha256: String,
    /// The APK's file name in the updates folder.
    pub file: String,
}

/// Syncthing on the server's machine (`GET /syncthing`); only `running` when it isn't.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Syncthing {
    pub running: bool,
    #[serde(default)]
    pub folders: Vec<SyncthingFolder>,
    #[serde(default)]
    pub devices: Vec<SyncthingDevice>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct SyncthingFolder {
    pub id: String,
    pub label: String,
    pub path: String,
    pub paused: bool,
    /// Syncthing's own word: idle, scanning, syncing, sync-preparing, error.
    pub state: String,
    /// Per cent of the folder in place.
    pub done: f64,
    /// Files that won't sync.
    pub errors: u64,
    /// Devices it is shared with, this one left out.
    pub devices: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct SyncthingDevice {
    pub name: String,
    pub connected: bool,
    pub paused: bool,
    /// When it was last seen (RFC 3339), empty when never.
    pub last_seen: String,
}

/// `POST /syncthing/rescan`: the folder to look over again.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Rescan {
    pub folder: String,
}
