//! `/hosts/{host}/{*rest}` for a worker: the request goes to that worker's server and its answer
//! (a conversation stream too) comes back as is. This machine's own name is served locally.

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

use super::client;
use crate::AppState;

pub async fn forward(
    State(state): State<AppState>,
    Path((host, rest)): Path<(String, String)>,
    request: Request,
) -> Response {
    let Some(url) = state.hosts.url(&host) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (mut parts, body) = request.into_parts();
    let query = parts
        .uri
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let Ok(uri) = format!("/{rest}{query}").parse() else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    parts.uri = uri;
    parts.headers.remove(header::HOST);
    parts.extensions = Default::default();
    match client::send(url, Request::from_parts(parts, body)).await {
        Ok(answer) => answer.map(Body::new).into_response(),
        Err(why) => (StatusCode::BAD_GATEWAY, why).into_response(),
    }
}
