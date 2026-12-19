//! Syncthing on this machine, for the phone's Settings → Syncthing (`GET /syncthing`): each
//! folder (up to date, syncing and how far, or what's wrong) and each device (connected, last
//! seen); `POST /syncthing/rescan`. Asks Syncthing's own REST API, with the key from its config.

use std::path::Path;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use valerie_proto::sync::{Rescan, Syncthing, SyncthingDevice, SyncthingFolder};

/// Syncthing's API key and address, from its config in `home`.
fn access(home: &Path) -> Option<(String, String)> {
    let places = [
        ".local/state/syncthing/config.xml",
        ".config/syncthing/config.xml",
    ];
    let config = places
        .iter()
        .find_map(|p| std::fs::read_to_string(home.join(p)).ok())?;
    let between = |text: &str, open: &str, close: &str| -> Option<String> {
        let from = text.find(open)? + open.len();
        Some(text[from..].split(close).next()?.trim().to_string())
    };
    let key = between(&config, "<apikey>", "</apikey>")?;
    let gui = config.find("<gui").map(|at| &config[at..]);
    let addr = gui.and_then(|g| between(g, "<address>", "</address>"));
    // "dynamic" (or none) is the default port.
    let addr = addr
        .filter(|a| a.contains(':'))
        .unwrap_or("127.0.0.1:8384".into());
    Some((key, format!("http://{addr}")))
}

async fn call(method: &str, path: &str) -> Option<Value> {
    let (key, base) = access(&crate::home::dir())?;
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("X-API-Key", key)
        .body(Body::empty())
        .ok()?;
    let answer = crate::hosts::client::send(&base, req).await.ok()?;
    if !answer.status().is_success() {
        return None;
    }
    let body = axum::body::to_bytes(Body::new(answer.into_body()), 1 << 22).await;
    Some(serde_json::from_slice(&body.ok()?).unwrap_or(Value::Null))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

async fn folder(f: &Value) -> SyncthingFolder {
    let id = text(&f["id"]);
    let s = call("GET", &format!("/rest/db/status?folder={id}")).await;
    let s = s.unwrap_or(json!({}));
    let need = s["needBytes"].as_f64().unwrap_or(0.0);
    let global = s["globalBytes"].as_f64().unwrap_or(0.0);
    let label = text(&f["label"]);
    SyncthingFolder {
        label: if label.is_empty() { id.clone() } else { label },
        path: text(&f["path"]),
        paused: f["paused"].as_bool().unwrap_or(false),
        state: text(&s["state"]),
        done: if global > 0.0 {
            ((global - need) / global * 100.0).round()
        } else {
            100.0
        },
        errors: s["errors"].as_u64().unwrap_or(0) + s["pullErrors"].as_u64().unwrap_or(0),
        devices: f["devices"]
            .as_array()
            .map_or(0, |d| d.len().saturating_sub(1)),
        id,
    }
}

pub async fn status() -> Json<Syncthing> {
    let Some(folders) = call("GET", "/rest/config/folders").await else {
        return Json(Syncthing::default());
    };
    let devices = call("GET", "/rest/config/devices")
        .await
        .unwrap_or(json!([]));
    let me = call("GET", "/rest/system/status").await.unwrap_or_default();
    let me = text(&me["myID"]);
    let conns = call("GET", "/rest/system/connections")
        .await
        .unwrap_or_default();
    let seen = call("GET", "/rest/stats/device").await.unwrap_or_default();
    let mut out = Syncthing {
        running: true,
        ..Syncthing::default()
    };
    for f in folders.as_array().into_iter().flatten() {
        out.folders.push(folder(f).await);
    }
    for d in devices.as_array().into_iter().flatten() {
        let id = text(&d["deviceID"]);
        if id == me {
            continue;
        }
        out.devices.push(SyncthingDevice {
            name: text(&d["name"]),
            connected: conns["connections"][&id]["connected"]
                .as_bool()
                .unwrap_or(false),
            paused: d["paused"].as_bool().unwrap_or(false),
            last_seen: text(&seen[&id]["lastSeen"]),
        });
    }
    Json(out)
}

pub async fn rescan(Json(r): Json<Rescan>) -> Response {
    let ok = !r.folder.is_empty()
        && r.folder
            .chars()
            .all(|c| c.is_alphanumeric() || "-_.".contains(c));
    if ok
        && call("POST", &format!("/rest/db/scan?folder={}", r.folder))
            .await
            .is_some()
    {
        StatusCode::NO_CONTENT.into_response()
    } else {
        (StatusCode::BAD_GATEWAY, "Syncthing didn't rescan").into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_and_address_come_from_the_config() {
        let home = std::env::temp_dir().join(format!("valerie-st-{}", std::process::id()));
        let dir = home.join(".config/syncthing");
        std::fs::create_dir_all(&dir).unwrap();
        let xml = "<configuration><gui enabled=\"true\">\n<address>127.0.0.1:8385</address>\n\
                   <apikey>abc123</apikey></gui></configuration>";
        std::fs::write(dir.join("config.xml"), xml).unwrap();
        let want = ("abc123".to_string(), "http://127.0.0.1:8385".to_string());
        assert_eq!(access(&home), Some(want));
        std::fs::remove_dir_all(&home).ok();
    }
}
