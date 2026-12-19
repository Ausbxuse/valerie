//! `GET /past` across machines: this machine's past sessions and every worker's (asked with the
//! same words), each tagged with its host, newest first; a worker that doesn't answer is left out.

use std::time::Duration;

use axum::body::Body;
use axum::http::Request;
use valerie_proto::past::{merge, Past, Pasts};

use super::client;
use crate::AppState;

/// A worker slower than this is left out of the list.
const WAIT: Duration = Duration::from_secs(8);
/// The largest list a worker may answer with.
const BODY_MAX: usize = 16 << 20;

/// The sessions here and on every worker with a message holding every word of `query`.
pub async fn gather(state: &AppState, query: &str) -> Pasts {
    let here = state.archive.find(query);
    let asks = state
        .hosts
        .urls
        .iter()
        .map(|(name, url)| ask(name, url, query));
    let (here, there) = futures::join!(here, futures::future::join_all(asks));
    let mut lists = vec![tagged(here.items, &state.hosts.name)];
    lists.extend(there);
    merge(lists)
}

/// One worker's list, tagged with the name this hub calls it; empty when it doesn't answer.
async fn ask(name: &str, url: &str, query: &str) -> Vec<Past> {
    let path = valerie_proto::past::find(query);
    let Ok(request) = Request::get(path).body(Body::empty()) else {
        return Vec::new();
    };
    let answer = tokio::time::timeout(WAIT, async {
        let answer = client::send(url, request).await.ok()?;
        let body = axum::body::to_bytes(Body::new(answer.into_body()), BODY_MAX);
        serde_json::from_slice::<Pasts>(&body.await.ok()?).ok()
    });
    let items = answer.await.ok().flatten().unwrap_or_default().items;
    tagged(items, name)
}

fn tagged(mut items: Vec<Past>, host: &str) -> Vec<Past> {
    for p in &mut items {
        p.host = host.to_owned();
    }
    items
}
