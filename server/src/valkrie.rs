//! Routes valerie-server doesn't serve itself, passed as they are to valkrie-sync on this machine
//! (when configured): its calendar, reminders, LESLEY, voice and the rest, for the phone
//! app. `/legacy/{*rest}` reaches valkrie-sync's own `/rest` where both serve a path differently.
//! The answer streams back (an event stream stays open); the caller's address goes along as
//! `X-Forwarded-For`, which valkrie-sync believes only from its loopback.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;

use crate::hosts::client;

/// Where `/legacy/…` goes, and what the server passes on when it has no route of its own.
pub const LEGACY: &str = "/legacy/{*rest}";

/// `router` with everything it doesn't route itself passed to the valkrie-sync at `base`
/// ("http://127.0.0.1:7878"); `router` unchanged without one.
pub fn behind(router: Router, base: Option<String>) -> Router {
    let Some(base) = base else { return router };
    let to: &'static str = Box::leak(base.into_boxed_str());
    let legacy = move |peer: ConnectInfo<SocketAddr>, request: Request| async move {
        let rest = request.uri().path().trim_start_matches("/legacy");
        let path = if rest.is_empty() {
            "/".to_owned()
        } else {
            rest.to_owned()
        };
        pass(to, peer, path, request).await
    };
    let rest = move |peer: ConnectInfo<SocketAddr>, request: Request| async move {
        let path = request.uri().path().to_owned();
        pass(to, peer, path, request).await
    };
    router.route(LEGACY, any(legacy)).fallback(rest)
}

async fn pass(
    base: &str,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    path: String,
    request: Request,
) -> Response {
    let (mut parts, body) = request.into_parts();
    let query = parts
        .uri
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let Ok(uri) = format!("{path}{query}").parse() else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    parts.uri = uri;
    parts.headers.remove(header::HOST);
    let from = HeaderValue::from_str(&peer.ip().to_string()).expect("an address is a header");
    parts.headers.insert("x-forwarded-for", from);
    parts.extensions = Default::default();
    match client::send(base, Request::from_parts(parts, body)).await {
        Ok(answer) => answer.map(Body::new).into_response(),
        Err(why) => (StatusCode::BAD_GATEWAY, why).into_response(),
    }
}
