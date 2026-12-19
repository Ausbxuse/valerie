//! valerie-server's router: every feature's routes behind the tailnet allowlist.

pub mod agents;
pub mod archive;
pub mod caller;
pub mod clip;
pub mod file;
pub mod home;
pub mod hosts;
pub mod notify;
pub mod started;
pub mod transfer;
pub mod updates;
pub mod usage;
pub mod valkrie;
pub mod vault;
pub mod wait;

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::sse::{Event as Frame, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::Router;
use futures::{Stream, StreamExt};
use valerie_proto::{routes, Event};

pub struct Config {
    /// Claude Code's folder, `~/.claude`.
    pub claude_dir: PathBuf,
    /// Serve only agents in this tmux server (its socket path); `None` serves every agent.
    pub tmux_socket: Option<String>,
    /// The user's notes folder (`~/Valkrie`), whose Home.md holds the todos.
    pub vault: PathBuf,
    /// The server's own files (`~/.local/share/valerie`): what is being sent between devices.
    pub data: PathBuf,
    /// Peers allowed to connect.
    pub clients: Vec<IpAddr>,
}

pub struct Shared {
    pub config: Config,
    pub sessions: agents::list::Sessions,
    /// Every past session here, indexed as its transcript changes.
    pub archive: archive::Archive,
    pub hosts: hosts::Remote,
    /// When the user last opened each agent here (`usage`'s seen marks).
    pub seen: tokio::sync::watch::Receiver<usage::marks::Marks>,
    /// The vault's stamp, as its watcher keeps it.
    pub stamp: tokio::sync::watch::Receiver<String>,
    /// The valkrie-sync this server passes on to (its base URL), if any.
    pub valkrie: Option<String>,
}

pub type AppState = Arc<Shared>;

/// Must run inside the tokio runtime: it starts watching Claude Code's session files.
pub fn router(config: Config) -> Router {
    hosted(config, hosts::Hosts::default())
}

/// The router of a machine named `hosts.name`, serving its workers' agents too.
pub fn hosted(config: Config, hosts: hosts::Hosts) -> Router {
    serve(config, hosts, None)
}

/// [`hosted`], passing what it doesn't route itself to the valkrie-sync at `valkrie`.
pub fn serve(config: Config, hosts: hosts::Hosts, valkrie: Option<String>) -> Router {
    let sessions = agents::list::watch(&config);
    let archive = archive::Archive::start(config.claude_dir.clone());
    let (vault, stamp) = vault::routes(config.vault.clone());
    let (status, seen) = usage::routes(
        config.claude_dir.clone(),
        hosts.name.clone(),
        sessions.clone(),
    );
    let sending = transfer::routes(hosts.name.clone(), config.data.join("transfers"));
    let mobile = updates::mobile::routes(updates::dir());
    let hosts = hosts::start(hosts);
    let state = Arc::new(Shared {
        config,
        sessions,
        archive,
        hosts,
        seen,
        stamp,
        valkrie: valkrie.clone(),
    });
    let local: Router = agents::routes()
        .route(routes::FILE, get(file::file))
        .route(routes::WAIT, get(wait::wait))
        .merge(vault)
        .merge(sending)
        .merge(clip::routes())
        .merge(updates::routes())
        .merge(mobile)
        .merge(status)
        .with_state(state.clone());
    let here = format!("/hosts/{}", state.hosts.name);
    let served = Router::new()
        .route(routes::HOSTED, any(hosts::forward::forward))
        .with_state(state.clone())
        .merge(local.clone())
        .nest(&here, local);
    valkrie::behind(served, valkrie).layer(middleware::from_fn_with_state(state, only_clients))
}

/// Events as server-sent events, one JSON `data:` line each; a comment every minute shows the
/// client the line is alive.
pub fn sse(events: impl Stream<Item = Event> + Send + 'static) -> impl IntoResponse {
    let frames = events.map(|event| {
        Ok::<_, Infallible>(Frame::default().json_data(event).expect("events serialize"))
    });
    Sse::new(frames).keep_alive(KeepAlive::new().interval(Duration::from_secs(60)))
}

async fn only_clients(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if state.config.clients.contains(&peer.ip()) {
        Ok(next.run(request).await)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
