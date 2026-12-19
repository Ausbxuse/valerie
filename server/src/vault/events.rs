//! The vault's stamp for devices to check (`GET /vault/stamp`) and the change stream
//! (`GET /events`): `Stamp` on connect, `Vault` for each batch of changes, a new `Stamp` when
//! another app is published. (The phone's long poll on it and the rest is `wait`.)

use axum::extract::State;
use axum::response::IntoResponse;
use axum::Json;
use tokio::sync::broadcast::error::RecvError;
use valerie_proto::sync::Stamp;
use valerie_proto::Event;

use super::Shared;

fn now(vault: &Shared) -> Stamp {
    Stamp {
        vault: vault.feed.stamp.borrow().clone(),
        app: *crate::updates::offered().borrow(),
    }
}

pub async fn stamp(State(vault): State<Shared>) -> Json<Stamp> {
    Json(now(&vault))
}

pub async fn events(State(vault): State<Shared>) -> impl IntoResponse {
    let first = Event::Stamp(now(&vault));
    let state = (
        vault.feed.batches.subscribe(),
        crate::updates::offered(),
        vault,
    );
    let rest = futures::stream::unfold(state, |(mut rx, mut apps, vault)| async move {
        loop {
            let event = tokio::select! {
                got = rx.recv() => match got {
                    Ok(b) => Event::Vault(b.event()),
                    Err(RecvError::Lagged(_)) => Event::Stamp(now(&vault)),
                    Err(RecvError::Closed) => return None,
                },
                moved = apps.changed() => match moved {
                    Ok(()) => Event::Stamp(now(&vault)),
                    Err(_) => continue,
                },
            };
            return Some((event, (rx, apps, vault)));
        }
    });
    crate::sse(futures::StreamExt::chain(
        futures::stream::iter([first]),
        rest,
    ))
}
