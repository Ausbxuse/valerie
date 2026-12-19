//! Sync with devices (`POST /sync`): the device sends every path with the hash it had at the last
//! sync (`base`) and its hash now (`local`), with the content of what it changed. One-sided changes
//! are applied, two-sided ones merged (notes line by line) or kept beside as a conflict copy;
//! the answer holds what the device must write and its new bases. Big transfers spread over
//! rounds: the device defers files, the server sets `more` when it held some back.

pub mod merge;
pub mod paths;
pub mod store;
#[cfg(test)]
mod sync_tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use valerie_proto::sync::{ClientFile, FileChange, SyncRequest, SyncResponse};

use paths::{hash, is_text};
use store::{put, Content};

/// Roughly how much file content one answer carries before the rest waits for the next round.
pub const RESPONSE_BUDGET: usize = 16 << 20;

type Client = BTreeMap<String, (ClientFile, Option<Vec<u8>>)>;

/// One sync of `device`; the caller holds the vault's lock.
pub fn sync(root: &Path, device: &str, req: SyncRequest) -> Result<SyncResponse, String> {
    let mut server: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
    for rel in paths::synced_files(root) {
        // Only what a device may write back is offered.
        if let (true, Ok(bytes)) = (paths::safe_path(&rel), std::fs::read(root.join(&rel))) {
            server.insert(rel, (hash(&bytes), bytes));
        }
    }
    let client = client_files(root, device, req.files)?;
    let mut round = Round {
        root,
        device,
        stamp: chrono::Local::now().format("%Y-%m-%d %H%M").to_string(),
        resp: SyncResponse::default(),
        budget: RESPONSE_BUDGET,
        extra: Vec::new(),
    };
    let all: BTreeSet<String> = server.keys().chain(client.keys()).cloned().collect();
    for path in all {
        round.path(path.clone(), client.get(&path), server.remove(&path))?;
    }
    for (path, content) in std::mem::take(&mut round.extra) {
        round.record(path, None, None, Some(content));
    }
    let resp = round.resp;
    let device_now = store::Device {
        last_sync: chrono::Local::now().to_rfc3339(),
        received: resp.received,
        sent: resp.changes.len(),
        conflicts: resp.conflicts.len(),
    };
    store::record_device(root, device, device_now);
    Ok(resp)
}

/// The device's files, each changed one's bytes checked against its hash; a path it mustn't
/// write is passed over (refusing the whole sync would refuse every one after).
fn client_files(root: &Path, device: &str, files: Vec<ClientFile>) -> Result<Client, String> {
    let mut client = Client::new();
    for f in files {
        if !paths::safe_path(&f.path) || paths::through_link(root, &f.path) {
            eprintln!("valerie-server: sync {device}: passed over {:?}", f.path);
            continue;
        }
        let mut bytes = None;
        if f.local.is_some() && f.local != f.base && !f.deferred {
            let content = f.content.as_deref();
            let content = content.ok_or_else(|| format!("no content for {}", f.path))?;
            let b = paths::decode(content, f.b64).map_err(|e| format!("{}: {e}", f.path))?;
            if Some(hash(&b)) != f.local {
                return Err(format!("content for {} doesn't match its hash", f.path));
            }
            bytes = Some(b);
        }
        client.insert(f.path.clone(), (f, bytes));
    }
    Ok(client)
}

struct Round<'a> {
    root: &'a Path,
    device: &'a str,
    /// When, in conflict copies' names.
    stamp: String,
    resp: SyncResponse,
    budget: usize,
    /// Conflict copies made, handed to the device after the rest.
    extra: Vec<(String, (String, Vec<u8>))>,
}

impl Round<'_> {
    fn path(
        &mut self,
        path: String,
        c: Option<&(ClientFile, Option<Vec<u8>>)>,
        s: Content,
    ) -> Result<(), String> {
        if let Some((f, _)) = c.filter(|(f, _)| f.deferred) {
            self.resp.bases.insert(path, f.base.clone());
            self.resp.more = true;
            return Ok(());
        }
        let base = c.and_then(|(f, _)| f.base.clone());
        let local_hash = c.and_then(|(f, _)| f.local.clone());
        let local: Content =
            c.and_then(|(f, b)| Some((f.local.clone()?, b.clone().unwrap_or_default())));
        let s_hash = s.as_ref().map(|s| s.0.clone());
        // Not over a change made here since this sync read the vault (LESLEY, Syncthing).
        let now = std::fs::read(self.root.join(&path)).ok().map(|b| hash(&b));
        if local_hash != base && s_hash != local_hash && now != s_hash {
            self.resp.bases.insert(path, base);
            self.resp.more = true;
            return Ok(());
        }
        let result = if local_hash == base || s_hash == local_hash {
            s
        } else {
            self.take(&path, &base, local, s)
                .map_err(|e| format!("{path}: {e}"))?
        };
        self.record(path, base, local_hash, result);
        Ok(())
    }

    /// The device changed `path`: its version, a merge, or the server's with a conflict copy.
    fn take(
        &mut self,
        path: &str,
        base: &Option<String>,
        local: Content,
        s: Content,
    ) -> std::io::Result<Content> {
        if let (Some(l), Some(sv)) = (&local, &s) {
            if paths::gutted(path, &l.1, &sv.1) {
                return self.conflict(path, l.clone(), sv.clone());
            }
        }
        if s.as_ref().map(|s| &s.0) == base.as_ref() {
            put(self.root, path, &local)?;
            self.resp.received += 1;
            return Ok(local);
        }
        match (local, s) {
            (Some(l), Some(sv)) => match self.merged(path, base, &l, &sv) {
                Some(m) => {
                    let r = Some((hash(m.as_bytes()), m.into_bytes()));
                    if r.as_ref().map(|r| &r.0) != Some(&sv.0) {
                        put(self.root, path, &r)?;
                    }
                    self.resp.received += 1;
                    Ok(r)
                }
                None => self.conflict(path, l, sv),
            },
            // An edit on one side beats a removal on the other.
            (Some(l), None) => {
                put(self.root, path, &Some(l.clone()))?;
                self.resp.received += 1;
                Ok(Some(l))
            }
            (None, sv) => Ok(sv),
        }
    }

    fn merged(
        &self,
        path: &str,
        base: &Option<String>,
        l: &(String, Vec<u8>),
        s: &(String, Vec<u8>),
    ) -> Option<String> {
        let (lt, st) = (String::from_utf8_lossy(&l.1), String::from_utf8_lossy(&s.1));
        if path.ends_with(".times") {
            return Some(merge::merge_times(&lt, &st));
        }
        let base = store::base_text(self.root, path, base).filter(|_| is_text(path))?;
        merge::merge3(&base, &lt, &st)
    }

    /// Keeps the device's version beside the server's, which stays.
    fn conflict(
        &mut self,
        path: &str,
        l: (String, Vec<u8>),
        s: (String, Vec<u8>),
    ) -> std::io::Result<Content> {
        let cp = paths::conflict_path(self.root, path, self.device, &self.stamp);
        put(self.root, &cp, &Some(l.clone()))?;
        eprintln!("valerie-server: sync {}: conflict copy {cp}", self.device);
        self.resp.conflicts.push(cp.clone());
        self.extra.push((cp, l));
        Ok(Some(s))
    }

    fn record(&mut self, path: String, base: Option<String>, local: Option<String>, r: Content) {
        if let Some((h, bytes)) = &r {
            store::keep_blob(self.root, &path, h, bytes);
        }
        let rh = r.as_ref().map(|r| r.0.clone());
        if rh != local {
            let size = r.as_ref().map_or(0, |r| r.1.len());
            // Never what came of the device's own change: kept on its old base, it would send
            // that change again and a merge be taken for a conflict.
            if size > self.budget && !self.resp.changes.is_empty() && local == base {
                self.resp.bases.insert(path, base);
                self.resp.more = true;
                return;
            }
            self.budget = self.budget.saturating_sub(size);
            let (content, b64) = match &r {
                Some((_, bytes)) => {
                    let (c, b) = paths::encode(&path, bytes);
                    (Some(c), b)
                }
                None => (None, false),
            };
            let hash = rh.clone();
            let change = FileChange {
                path: path.clone(),
                hash,
                content,
                b64,
            };
            self.resp.changes.push(change);
        }
        self.resp.bases.insert(path, rh);
    }
}
