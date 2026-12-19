//! `PUT /transfers/{id}?offset=`: a file's bytes into the store as they arrive, then its check.
//! The writing goes on by itself when the sender's line drops, so what came is never half a write.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures::StreamExt;
use tokio::io::AsyncWriteExt;
use valerie_proto::transfer::Transfer;

use super::{failed, gone, From, Shared};

/// The one writer of an upload, until dropped.
struct Writing(Shared, String);

impl Writing {
    fn claim(hub: &Shared, id: &str) -> Option<Writing> {
        let mut writing = hub.writing.lock().unwrap_or_else(|e| e.into_inner());
        let free = writing.insert(id.to_owned());
        free.then(|| Writing(hub.clone(), id.to_owned()))
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        let mut writing = self.0.writing.lock().unwrap_or_else(|e| e.into_inner());
        writing.remove(&self.1);
    }
}

pub async fn upload(
    State(hub): State<Shared>,
    Path(id): Path<String>,
    Query(from): Query<From>,
    body: Body,
) -> Response {
    let Some(claim) = Writing::claim(&hub, &id) else {
        return (StatusCode::CONFLICT, "still taking the last piece").into_response();
    };
    let Some(t) = hub.store.get(&id) else {
        return gone();
    };
    if t.ready {
        return Json(t).into_response();
    }
    if t.received != from.offset {
        return (StatusCode::CONFLICT, Json(t)).into_response();
    }
    let done = tokio::spawn(async move {
        let done = write(&hub, t, body).await;
        drop(claim);
        if let Ok(t) = &done {
            hub.arrived(t.clone()).await;
        }
        done
    });
    match done.await {
        Ok(Ok(t)) => Json(t).into_response(),
        Ok(Err(e)) => failed(e),
        Err(e) => failed(std::io::Error::other(e)),
    }
}

async fn write(hub: &Shared, t: Transfer, body: Body) -> std::io::Result<Transfer> {
    let path = hub.store.data(&t.id);
    let mut file = tokio::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .await?;
    let mut bytes = body.into_data_stream();
    let mut left = t.size - t.received;
    let mut broke = None;
    while let Some(piece) = bytes.next().await {
        let piece = match piece {
            Ok(piece) => piece,
            Err(e) => {
                broke = Some(std::io::Error::other(e));
                break;
            }
        };
        if piece.len() as u64 > left {
            broke = Some(std::io::Error::other("more bytes than its size"));
            break;
        }
        file.write_all(&piece).await?;
        left -= piece.len() as u64;
    }
    file.flush().await?;
    if let Some(e) = broke {
        return Err(e);
    }
    if left > 0 {
        return Err(std::io::Error::other(format!("{left} bytes are missing")));
    }
    let hub = hub.clone();
    tokio::task::spawn_blocking(move || hub.store.finish(t)).await?
}
