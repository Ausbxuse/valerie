//! Sending between devices: the hub takes a file, text or link for a device and keeps it in
//! that device's inbox until the device has it (`valerie send`, valerie mobile's Send). A file
//! goes to and from disk in a stream, and an upload that broke off goes on where it stopped.

pub mod collect;
pub mod devices;
pub mod receive;
pub mod store;
pub mod tailnet;
mod upload;

use std::collections::HashSet;
use std::io::SeekFrom;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::watch;
use valerie_proto::transfer::{Device, NewTransfer, Sent, Transfer};
use valerie_proto::{routes as r, Event};

use devices::Devices;
use store::Store;

pub struct Post {
    store: Store,
    devices: Devices,
    /// Changes whenever some inbox does.
    changed: watch::Sender<()>,
    /// Uploads being written now: one writer each.
    writing: Mutex<HashSet<String>>,
}

type Shared = Arc<Post>;

/// The routes of the hub named `me`, whose transfers live in `dir`. Must run inside the tokio
/// runtime: it delivers what still waits for the hub itself.
pub fn routes<S: Clone + Send + Sync + 'static>(me: String, dir: PathBuf) -> Router<S> {
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("transfer: {}: {e}", dir.display());
    }
    let hub = Arc::new(Post {
        devices: Devices::load(me, dir.join("devices.json")),
        store: Store(dir),
        changed: watch::Sender::new(()),
        writing: Mutex::default(),
    });
    for t in hub.store.inbox(&hub.devices.me) {
        tokio::spawn(hub.clone().arrived(t));
    }
    Router::new()
        .route(r::DEVICES, get(devices))
        .route(r::TRANSFERS, post(start))
        .route(r::TRANSFER, get(one).put(upload::upload).delete(taken))
        .route(r::TRANSFER_DATA, get(data))
        .route(r::INBOX, get(inbox))
        .with_state(hub)
}

impl Post {
    /// `t` is all here: into this computer's download folder when it is for the hub, else its
    /// device hears of it.
    async fn arrived(self: Arc<Post>, t: Transfer) {
        if t.to == self.devices.me {
            let (data, dir) = (self.store.data(&t.id), receive::downloads());
            match receive::keep(&t, &data, &dir) {
                Ok(kept) => {
                    let _ = self.store.remove(&t.id);
                    receive::tell(&t, &kept).await;
                }
                Err(e) => eprintln!("transfer: {} isn't kept: {e}", t.name),
            }
        }
        self.changed.send_replace(());
    }
}

async fn devices(State(hub): State<Shared>) -> Json<Vec<Device>> {
    Json(hub.devices.list(&tailnet::devices().await))
}

async fn start(State(hub): State<Shared>, Json(new): Json<NewTransfer>) -> Response {
    let device = match hub.devices.find(&new.to, &tailnet::devices().await) {
        Ok(device) => device,
        Err(why) => return (StatusCode::NOT_FOUND, why).into_response(),
    };
    let transfer = match hub.store.start(new, device.name.clone()) {
        Ok(t) => t,
        Err(e) => return failed(e),
    };
    if transfer.ready {
        tokio::spawn(hub.arrived(transfer.clone()));
    }
    Json(Sent { transfer, device }).into_response()
}

async fn one(State(hub): State<Shared>, Path(id): Path<String>) -> Response {
    match hub.store.get(&id) {
        Some(t) => Json(t).into_response(),
        None => gone(),
    }
}

async fn taken(State(hub): State<Shared>, Path(id): Path<String>) -> Response {
    if hub.store.get(&id).is_none() {
        return gone();
    }
    if let Err(e) = hub.store.remove(&id) {
        return failed(e);
    }
    hub.changed.send_replace(());
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct From {
    #[serde(default)]
    offset: u64,
}

async fn data(
    State(hub): State<Shared>,
    Path(id): Path<String>,
    Query(from): Query<From>,
) -> Response {
    let Some(t) = hub.store.get(&id).filter(|t| t.ready && t.text.is_none()) else {
        return gone();
    };
    let opened = async {
        let mut file = tokio::fs::File::open(hub.store.data(&id)).await?;
        file.seek(SeekFrom::Start(from.offset)).await?;
        Ok::<_, std::io::Error>(file)
    };
    let file = match opened.await {
        Ok(file) => file,
        Err(e) => return failed(e),
    };
    let left = t.size.saturating_sub(from.offset);
    ([(header::CONTENT_LENGTH, left)], pieces(file)).into_response()
}

/// A file's bytes from where it stands (to its end, or `take`'s), read as the peer takes them.
pub(crate) fn pieces(file: impl tokio::io::AsyncRead + Unpin + Send + 'static) -> Body {
    Body::from_stream(futures::stream::try_unfold(file, |mut file| async {
        let mut piece = Vec::with_capacity(256 * 1024);
        let n = file.read_buf(&mut piece).await?;
        Ok::<_, std::io::Error>((n > 0).then_some((piece, file)))
    }))
}

#[derive(Deserialize)]
struct Who {
    device: String,
    #[serde(default)]
    os: String,
}

async fn inbox(
    State(hub): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(mut who): Query<Who>,
) -> Response {
    if who.device.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "which device?").into_response();
    }
    who.device = follower(peer.ip(), &headers, who.device).await;
    let following = Following::start(hub, who);
    let changes = following.hub.changed.subscribe();
    let events = futures::stream::unfold(
        (following, changes, true),
        |(following, mut changes, first)| async move {
            if !first {
                changes.changed().await.ok()?;
            }
            changes.borrow_and_update();
            let waiting = following.hub.store.inbox(&following.name);
            Some((Event::Inbox(waiting), (following, changes, false)))
        },
    );
    crate::sse(events).into_response()
}

/// The name a device's inbox goes by: from another machine its tailnet name (the one `/devices`
/// lists and `valerie send` names), whatever it calls itself, so one phone has one inbox; from
/// this machine (the emulator, a test), or while the tailnet doesn't say, the name it gives.
async fn follower(ip: IpAddr, headers: &HeaderMap, said: String) -> String {
    let me = crate::hosts::hostname();
    let named = crate::caller::name(ip, headers).await;
    let known = named != me && named.parse::<IpAddr>().is_err();
    if ip.is_loopback() || !known {
        said
    } else {
        named
    }
}

/// A device's open inbox stream: the device is there until it is dropped.
struct Following {
    hub: Shared,
    name: String,
}

impl Following {
    fn start(hub: Shared, who: Who) -> Following {
        hub.devices.heard(&who.device, Some(&who.os), 1);
        let name = who.device;
        Following { hub, name }
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        self.hub.devices.heard(&self.name, None, -1);
    }
}

fn gone() -> Response {
    (StatusCode::NOT_FOUND, "no such transfer").into_response()
}

fn failed(e: std::io::Error) -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
}
