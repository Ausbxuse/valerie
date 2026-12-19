//! Talking to valerie-server: follows its event streams and sends requests. Every call blocks;
//! the window runs them off its main thread and gets events through a channel.

use std::io::{BufRead, BufReader};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{Context, Task};
use valerie_proto::{Event, routes};

/// An installed local package owns its server until a hub is explicitly selected.
pub fn base() -> String {
    if crate::standalone::enabled() {
        return crate::standalone::endpoint().to_owned();
    }
    crate::connections::settings()
        .hub
        .clone()
        .unwrap_or_else(|| "http://127.0.0.1:7900".into())
}

/// Keep the private API off environment HTTP proxies, even if NO_PROXY is unset.
fn http(url: &str) -> ureq::Agent {
    static DIRECT: LazyLock<ureq::Agent> =
        LazyLock::new(|| ureq::Agent::config_builder().proxy(None).build().into());
    if url.starts_with("http://127.0.0.1:") {
        DIRECT.clone()
    } else {
        ureq::Agent::new_with_defaults()
    }
}

/// Follows the event stream at `path` on its own thread, handing each event to the view
/// through `on` until the task (or the view) is dropped. `GET /agents` also follows this
/// machine's own server when it has one (`local`).
pub fn stream<V: 'static>(
    path: String,
    cx: &mut Context<V>,
    on: impl Fn(&mut V, Event, &mut Context<V>) + 'static,
) -> Task<()> {
    let (tx, rx) = unbounded();
    match crate::local::base().filter(|_| path == routes::AGENTS) {
        Some(here) => crate::local::agents(here, tx),
        None => {
            std::thread::spawn(move || {
                let (base, path) = target(&path);
                follow(&base, &path, &mut |line| match line {
                    Line::Up(up) => {
                        link(up);
                        !tx.is_closed()
                    }
                    Line::Event(event) => tx.unbounded_send(*event).is_ok(),
                })
            });
        }
    }
    crate::feed::feed(rx, cx, on)
}

/// What a followed stream says: its line came up or dropped, or an event.
pub enum Line {
    Up(bool),
    Event(Box<Event>),
}

/// The server and path a route goes to: this machine's own server for its agents, else the hub.
fn target(path: &str) -> (String, String) {
    crate::local::route(path).unwrap_or_else(|| (base(), path.to_owned()))
}

/// Follows the event stream at `base` + `path` until `on` says stop, reconnecting when the line
/// drops (the server sends a fresh `Agents` or `Reset` on every connect, so nothing is missed).
pub fn follow(base: &str, path: &str, on: &mut dyn FnMut(Line) -> bool) {
    let mut wait = Duration::from_secs(1);
    loop {
        let answer = http(base).get(format!("{base}{path}")).call();
        // A status (a route this server lacks) is still an answer: the link is up.
        let up = matches!(answer, Ok(_) | Err(ureq::Error::StatusCode(_)));
        if !on(Line::Up(up)) {
            return;
        }
        if let Ok(mut response) = answer {
            wait = Duration::from_secs(1);
            let lines = BufReader::new(response.body_mut().as_reader()).lines();
            for line in lines.map_while(Result::ok) {
                let event = line
                    .strip_prefix("data: ")
                    .and_then(|d| serde_json::from_str(d).ok());
                if let Some(event) = event
                    && !on(Line::Event(Box::new(event)))
                {
                    return;
                }
            }
            if !on(Line::Up(false)) {
                return;
            }
        }
        // While the server is away: retry, waiting twice as long each time, up to 30 s.
        std::thread::sleep(wait);
        wait = (wait * 2).min(Duration::from_secs(30));
    }
}

/// Types the text into the agent at `path` (its `routes::send`); `Err` holds why it didn't land.
pub fn send(path: String, text: &str) -> Result<(), String> {
    post(&path, serde_json::json!({ "text": text })).map(drop)
}

/// Who hears when a stream's line comes up (`true`) or drops (`false`).
static LINK: Mutex<Vec<UnboundedSender<bool>>> = Mutex::new(Vec::new());

/// Tells `tx` each time a stream connects or loses the server.
pub fn watch_link(tx: UnboundedSender<bool>) {
    LINK.lock().expect("link watchers").push(tx);
}

/// Tells the link watchers the hub's line came up or dropped.
pub fn link(up: bool) {
    let mut watchers = LINK.lock().expect("link watchers");
    watchers.retain(|tx| tx.unbounded_send(up).is_ok());
}

/// `POST`s `body` as JSON to `path`: the answer's body, or why there is none.
/// A refusal's own words (the server's reason) are the error.
pub fn post(path: &str, body: serde_json::Value) -> Result<String, String> {
    let (base, path) = target(path);
    let request = http(&base).post(format!("{base}{path}"));
    let config = request.config().http_status_as_error(false).build();
    worded(config.send_json(body))
}

/// The answer's body; a refusal's own words are the error.
fn worded(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<String, String> {
    match response {
        Ok(mut r) if r.status().is_success() => {
            r.body_mut().read_to_string().map_err(|e| e.to_string())
        }
        Ok(mut r) => {
            let why = r.body_mut().read_to_string().unwrap_or_default();
            let code = r.status().as_u16();
            Err(Some(why)
                .filter(|w| !w.trim().is_empty())
                .unwrap_or(format!("the server answered {code}")))
        }
        Err(e) => Err(e.to_string()),
    }
}

/// `GET`s `path`: the answer's body, or why there is none.
/// The past sessions' list also holds this machine's own.
pub fn get(path: &str) -> Result<String, String> {
    if let Some(merged) = crate::local::past(path) {
        return merged;
    }
    let (base, path) = target(path);
    get_at(&base, &path)
}

/// `GET`s `path` from the server at `base`: the answer's body, or why there is none.
pub fn get_at(base: &str, path: &str) -> Result<String, String> {
    answer(http(base).get(format!("{base}{path}")).call())
}

/// `POST`s raw `bytes` to `path`: the answer's body, or why there is none.
pub fn post_bytes(path: &str, bytes: &[u8]) -> Result<String, String> {
    let (base, path) = target(path);
    answer(http(&base).post(format!("{base}{path}")).send(bytes))
}

/// `PUT`s what `bytes` gives to `path` as it is read (a file of any size).
pub fn put(path: &str, mut bytes: impl std::io::Read) -> Result<String, String> {
    let (base, path) = target(path);
    let body = ureq::SendBody::from_reader(&mut bytes);
    let request = http(&base).put(format!("{base}{path}"));
    let config = request.config().http_status_as_error(false).build();
    worded(config.send(body))
}

/// `GET`s `path`'s raw bytes (an image, a remote window's file up to `FILE_MAX`), or why
/// there are none; a full http(s) address is fetched as it is (a note's web picture).
pub fn get_bytes(path: &str) -> Result<Vec<u8>, String> {
    let url = url(path);
    match http(&url).get(url).call() {
        Ok(mut r) => {
            let body = r.body_mut().with_config().limit(routes::FILE_MAX);
            body.read_to_vec().map_err(|e| e.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// `path`'s bytes written to `dest` in ranges of 32 MB, so a file of any size arrives without
/// being held whole (a whole-file read stops at `routes::FILE_MAX`; a server that ignores the range
/// answers whole, up to that).
pub fn get_to_file(path: &str, dest: &std::path::Path) -> Result<(), String> {
    use std::io::Write;
    const PIECE: u64 = 32 << 20;
    let mut out = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let url = url(path);
    let mut at = 0u64;
    loop {
        let range = format!("bytes={at}-{}", at + PIECE - 1);
        let mut r = match http(&url).get(&url).header("Range", &range).call() {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(416)) => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        let whole = r.status().as_u16() == 200;
        let limit = if whole { routes::FILE_MAX } else { PIECE };
        let body = r.body_mut().with_config().limit(limit);
        let bytes = body.read_to_vec().map_err(|e| e.to_string())?;
        out.write_all(&bytes).map_err(|e| e.to_string())?;
        at += bytes.len() as u64;
        if whole || (bytes.len() as u64) < PIECE {
            return Ok(());
        }
    }
}

/// `path`'s full address on the server that serves it (for ffmpeg or mpv to read a remote
/// file through, in ranges); a full http(s) address as it is.
pub fn url(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_owned();
    }
    let (base, path) = target(path);
    format!("{base}{path}")
}

fn answer(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<String, String> {
    match response {
        Ok(mut r) => r.body_mut().read_to_string().map_err(|e| e.to_string()),
        Err(ureq::Error::StatusCode(code)) => Err(format!("the server answered {code}")),
        Err(e) => Err(e.to_string()),
    }
}
