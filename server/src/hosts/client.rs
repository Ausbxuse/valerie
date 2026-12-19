//! One HTTP/1.1 request to another valerie-server, over its own connection; the answer's body
//! streams (an SSE stream stays open as long as the caller reads it).

use std::time::Duration;

use axum::body::Body;
use axum::http::{header, HeaderValue, Request, Response};
use futures::{Stream, StreamExt};
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;
use valerie_proto::Event;

/// A tailnet peer that doesn't accept by then is down.
const CONNECT: Duration = Duration::from_secs(5);
/// A server's stream comments every minute; silence this long means it is gone.
const SILENCE: Duration = Duration::from_secs(90);

/// Sends `request` (its URI a bare path) to the server at `base` ("http://192.0.2.8:7900").
pub async fn send(base: &str, mut request: Request<Body>) -> Result<Response<Incoming>, String> {
    let authority = base.trim_start_matches("http://").trim_end_matches('/');
    let tcp = tokio::time::timeout(CONNECT, TcpStream::connect(authority))
        .await
        .map_err(|_| format!("{authority}: no answer"))?
        .map_err(|e| format!("{authority}: {e}"))?;
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(tcp))
        .await
        .map_err(|e| e.to_string())?;
    tokio::spawn(async move {
        let _ = connection.await;
    });
    let host = HeaderValue::from_str(authority).map_err(|e| e.to_string())?;
    request.headers_mut().insert(header::HOST, host);
    sender
        .send_request(request)
        .await
        .map_err(|e| e.to_string())
}

/// The events of the stream at `path`, until it ends or falls silent; `None` when the server
/// doesn't answer with one.
pub async fn events(base: &str, path: &str) -> Option<impl Stream<Item = Event> + Unpin> {
    let request = Request::get(path).body(Body::empty()).ok()?;
    let answer = send(base, request).await.ok()?;
    if !answer.status().is_success() {
        return None;
    }
    let data = Body::new(answer.into_body()).into_data_stream();
    let from = (data, Vec::new());
    let events = futures::stream::unfold(from, |(mut data, mut line)| async move {
        let next = tokio::time::timeout(SILENCE, data.next()).await;
        let chunk = next.ok()??.ok()?;
        let mut found = Vec::new();
        for &byte in chunk.iter() {
            if byte == b'\n' {
                found.extend(event(&line));
                line.clear();
            } else {
                line.push(byte);
            }
        }
        Some((futures::stream::iter(found), (data, line)))
    });
    Some(Box::pin(events.flatten()))
}

/// The event in one SSE line, if it holds one.
fn event(line: &[u8]) -> Option<Event> {
    serde_json::from_slice(line.strip_prefix(b"data: ")?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_data_lines_are_events() {
        let list =
            br#"data: {"type":"agents","data":[{"pid":3,"name":"a","cwd":"/","status":"idle"}]}"#;
        assert!(matches!(event(list), Some(Event::Agents(a)) if a[0].pid == 3));
        assert_eq!(event(b": keep-alive"), None);
    }
}
