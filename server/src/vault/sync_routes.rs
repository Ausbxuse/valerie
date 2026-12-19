//! The sync and trash routes: `POST /sync` (under the vault's lock, its writes committed as the
//! device's), `GET /trash`, `POST /trash/restore` and `/trash/delete`.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use valerie_proto::sync::{Restored, SyncRequest, TrashList, TrashName};

use super::{blocking, sync, trash, Shared};

fn refused(code: StatusCode, e: impl ToString) -> Response {
    (code, Json(json!({"error": e.to_string()}))).into_response()
}

pub async fn sync(
    State(vault): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(req): Json<SyncRequest>,
) -> Response {
    let device = req.device.clone().filter(|d| !d.trim().is_empty());
    let device = device.unwrap_or_else(|| peer.ip().to_string());
    if req.files.iter().any(|f| f.content.is_some()) {
        vault.writers.wrote(&device);
    }
    let done = blocking(vault, move |v| {
        let _held = v.lock.lock().unwrap_or_else(|e| e.into_inner());
        Ok(sync::sync(&v.root, &device, req))
    });
    match done.await {
        Ok(Ok(r)) => Json(r).into_response(),
        Ok(Err(e)) => refused(StatusCode::BAD_REQUEST, e),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

pub async fn list(State(vault): State<Shared>) -> Response {
    match blocking(vault, |v| Ok(trash::list(&v.root))).await {
        Ok(items) => Json(TrashList { items }).into_response(),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

pub async fn action(
    State(vault): State<Shared>,
    Path(action): Path<String>,
    Json(it): Json<TrashName>,
) -> Response {
    let done = blocking(vault, move |v| {
        let _held = v.lock.lock().unwrap_or_else(|e| e.into_inner());
        match action.as_str() {
            "restore" => {
                trash::restore(&v.root, &it.name).map(|restored| json!(Restored { restored }))
            }
            "delete" => trash::delete(&v.root, &it.name).map(|()| json!({"ok": true})),
            _ => Err(std::io::Error::other("unknown action")),
        }
    });
    match done.await {
        Ok(v) => Json(v).into_response(),
        Err(e) => refused(StatusCode::BAD_REQUEST, e),
    }
}
