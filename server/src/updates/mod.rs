//! Android releases handed to phones: valerie mobile's, the Valkrie app's (`GET /app/latest`, `GET /app/valkrie.apk`; its page: `mobile`): the release
//! valkrie's `publish-apk` wrote into its updates folder (`latest.json` beside the APK), served
//! read-only; the version offered, kept current by a watch on that folder.

pub mod mobile;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures::StreamExt;
use inotify::WatchMask;
use tokio::sync::watch;
use valerie_proto::routes as r;
use valerie_proto::sync::Release;

/// The updates folder: `$VALERIE_UPDATES`, else valkrie's `~/.local/share/valkrie/updates`.
pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("VALERIE_UPDATES") {
        return d.into();
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    data.unwrap_or_else(|| crate::home::dir().join(".local/share"))
        .join("valkrie/updates")
}

pub fn latest() -> Option<Release> {
    latest_in(&dir())
}

fn latest_in(dir: &Path) -> Option<Release> {
    let text = std::fs::read_to_string(dir.join("latest.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// The version code offered, 0 for none, as it changes. Must first run inside the tokio
/// runtime: it starts watching the folder.
pub fn offered() -> watch::Receiver<u64> {
    static OFFERED: OnceLock<watch::Receiver<u64>> = OnceLock::new();
    OFFERED.get_or_init(start).clone()
}

fn code() -> u64 {
    latest().map_or(0, |r| r.version_code)
}

fn start() -> watch::Receiver<u64> {
    let (tx, rx) = watch::channel(code());
    let mask = WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::DELETE;
    if let Some(mut changes) = crate::notify::folder(&dir(), mask) {
        tokio::spawn(async move {
            while let Some(Ok(_)) = changes.next().await {
                tx.send_if_modified(|was| {
                    let now = code();
                    (*was != now).then(|| *was = now).is_some()
                });
            }
        });
    }
    rx
}

pub fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route(r::APP_LATEST, get(release))
        .route(r::APP_APK, get(apk))
}

async fn release() -> Response {
    match latest() {
        Some(r) => Json(r).into_response(),
        None => (StatusCode::NOT_FOUND, "no app published").into_response(),
    }
}

async fn apk() -> Response {
    apk_in(&dir()).await
}

/// The APK `dir`'s release names, read as the phone takes it.
async fn apk_in(dir: &Path) -> Response {
    let Some(release) = latest_in(dir).filter(|r| !r.file.contains('/')) else {
        return (StatusCode::NOT_FOUND, "no app published").into_response();
    };
    let Ok(file) = tokio::fs::File::open(dir.join(&release.file)).await else {
        return (StatusCode::NOT_FOUND, "the published app is missing").into_response();
    };
    let kind = "application/vnd.android.package-archive";
    let name = format!("attachment; filename=\"{}\"", release.file);
    let headers = [
        (header::CONTENT_TYPE, kind.to_string()),
        (header::CONTENT_DISPOSITION, name),
        (header::CONTENT_LENGTH, release.size.to_string()),
    ];
    (headers, crate::transfer::pieces(file)).into_response()
}
