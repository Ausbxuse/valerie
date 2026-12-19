//! The user's own devices on the tailnet (`tailscale status`), as valkrie-sync's `/devices` listed
//! them for valerie mobile 0.50: each can be sent to, and what is sent waits in its inbox here
//! until it follows it. Read only by a server that asks for it ([`use_it`]: valerie-server's
//! `main`); a server in a test lists the devices it has heard alone.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use valerie_proto::transfer::Device;

/// How long one reading of the tailnet is believed.
const KEPT: Duration = Duration::from_secs(30);
/// `tailscale status` not answering in this long is no tailnet this time.
const ASK_MS: u64 = 3000;

static ON: AtomicBool = AtomicBool::new(false);
/// The last reading, and when.
static READ: Mutex<Option<(Instant, Vec<Device>)>> = Mutex::new(None);

/// From now on [`devices`] reads the tailnet.
pub fn use_it() {
    ON.store(true, Ordering::Relaxed);
}

/// This machine and the peers of its own user, by their short names; none when not asked to,
/// or while tailscale doesn't answer.
pub async fn devices() -> Vec<Device> {
    if !ON.load(Ordering::Relaxed) {
        return Vec::new();
    }
    if let Some((at, kept)) = READ.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if at.elapsed() < KEPT {
            return kept.clone();
        }
    }
    let asked = tokio::process::Command::new("tailscale")
        .args(["status", "--json"])
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_millis(ASK_MS), asked).await;
    let read = match out {
        Ok(Ok(out)) => serde_json::from_slice(&out.stdout).map(|v| mine(&v)),
        _ => return Vec::new(),
    };
    let found = read.unwrap_or_default();
    *READ.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), found.clone()));
    found
}

/// The devices in `tailscale status --json`'s `status` owned by its own user, itself first.
pub fn mine(status: &serde_json::Value) -> Vec<Device> {
    let me = &status["Self"];
    let owner = me["UserID"].as_u64();
    let peers = status["Peer"]
        .as_object()
        .into_iter()
        .flat_map(|p| p.values());
    let ours = peers.filter(|p| owner.is_some() && p["UserID"].as_u64() == owner);
    let device = |p: &serde_json::Value, online: bool| {
        let full = p["DNSName"].as_str().unwrap_or_default();
        Device {
            name: full.split('.').next().unwrap_or_default().to_owned(),
            os: p["OS"].as_str().unwrap_or_default().to_owned(),
            online,
            last_seen_ms: 0,
        }
    };
    let others = ours.map(|p| device(p, p["Online"].as_bool().unwrap_or(false)));
    let all = std::iter::once(device(me, true)).chain(others);
    all.filter(|d| !d.name.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_own_devices_by_short_name() {
        let status = serde_json::json!({
            "Self": {"DNSName": "hub1.tailnet.example.com.", "OS": "linux", "UserID": 1},
            "Peer": {
                "a": {"DNSName": "desk.tailnet.example.com.", "OS": "linux", "UserID": 1, "Online": false},
                "b": {"DNSName": "fold8.tailnet.example.com.", "OS": "android", "UserID": 1, "Online": true},
                "c": {"DNSName": "someone.tailnet.example.com.", "OS": "linux", "UserID": 7, "Online": true},
                "d": {"DNSName": "", "OS": "linux", "UserID": 1, "Online": true},
            }
        });
        let mut got: Vec<_> = mine(&status)
            .into_iter()
            .map(|d| (d.name, d.os, d.online))
            .collect();
        got.sort();
        let want = [
            ("desk", "linux", false),
            ("fold8", "android", true),
            ("hub1", "linux", true),
        ];
        let want: Vec<_> = want
            .iter()
            .map(|(n, o, on)| (n.to_string(), o.to_string(), *on))
            .collect();
        assert_eq!(got, want);
    }

    #[tokio::test]
    async fn nothing_unless_asked() {
        assert!(devices().await.is_empty());
    }
}
