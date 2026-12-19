//! valerie mobile's release (the Valkrie app, dev.valkrie, named valerie since 0.51.0): the page a
//! phone's browser installs it from (`GET /app`), the version offered (`GET /app/valerie.json`) and
//! the APK, from the folder valkrie's `publish-apk` writes into (`super::dir()`, as `/app/latest`).

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use valerie_proto::routes as r;

const PAGE: &str = include_str!("page.html");

pub fn routes<S: Clone + Send + Sync + 'static>(dir: PathBuf) -> Router<S> {
    Router::new()
        .route(r::MOBILE, get(page))
        .route(r::MOBILE_LATEST, get(latest))
        .route(r::MOBILE_APK, get(apk))
        .with_state(Arc::new(dir))
}

async fn page(State(dir): State<Arc<PathBuf>>) -> Response {
    match super::latest_in(&dir) {
        Some(release) => {
            let size = format!("{:.1} MB", release.size as f64 / 1e6);
            let page = PAGE.replace("VERSION", &release.version_name);
            Html(page.replace("SIZE", &size)).into_response()
        }
        None => none(),
    }
}

async fn latest(State(dir): State<Arc<PathBuf>>) -> Response {
    super::latest_in(&dir).map_or_else(none, |release| Json(release).into_response())
}

async fn apk(State(dir): State<Arc<PathBuf>>) -> Response {
    super::apk_in(&dir).await
}

fn none() -> Response {
    (StatusCode::NOT_FOUND, "valerie mobile isn't published yet").into_response()
}
