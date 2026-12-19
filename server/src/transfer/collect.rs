//! A computer the hub can't reach (desk) collects what was sent to it: its own valerie-server
//! follows its inbox on the hub, fetches each transfer, checks it and clears it from the hub.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request};
use futures::StreamExt;
use tokio::io::AsyncWriteExt;
use valerie_proto::transfer::{Kind, Transfer};
use valerie_proto::{routes, Event};

use super::{receive, store};
use crate::hosts::client;

const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);

/// Follows `me`'s inbox at `hub` into `dir` as long as the server runs.
pub async fn follow(hub: String, me: String, dir: PathBuf) {
    // Kept here, though its clearing from the hub may have failed: never fetched twice.
    let mut taken = HashSet::new();
    let mut pause = FIRST_PAUSE;
    loop {
        if let Some(mut events) = client::events(&hub, &routes::inbox(&me, "linux")).await {
            pause = FIRST_PAUSE;
            while let Some(event) = events.next().await {
                let Event::Inbox(waiting) = event else {
                    continue;
                };
                if let Err(e) = take(&hub, &dir, waiting, &mut taken).await {
                    eprintln!("inbox: {e}");
                    break;
                }
            }
        }
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

async fn take(
    hub: &str,
    dir: &Path,
    waiting: Vec<Transfer>,
    taken: &mut HashSet<String>,
) -> io::Result<()> {
    for t in waiting {
        if !taken.contains(&t.id) {
            std::fs::create_dir_all(dir)?;
            let part = dir.join(format!(".{}.part", t.id));
            if t.kind == Kind::File && !fetch(hub, &t, &part).await? {
                continue;
            }
            let kept = receive::keep(&t, &part, dir)?;
            taken.insert(t.id.clone());
            receive::tell(&t, &kept).await;
        }
        ask(hub, Method::DELETE, &routes::transfer(&t.id)).await?;
    }
    Ok(())
}

/// Brings the file's bytes into `part`, on from what an earlier try got; `false` when the hub
/// no longer has it.
async fn fetch(hub: &str, t: &Transfer, part: &Path) -> io::Result<bool> {
    let mut file = tokio::fs::OpenOptions::new();
    let mut file = file.create(true).append(true).open(part).await?;
    let have = file.metadata().await?.len();
    if have < t.size {
        let path = format!("{}/data?offset={have}", routes::transfer(&t.id));
        let Some(body) = ask(hub, Method::GET, &path).await? else {
            let _ = std::fs::remove_file(part);
            return Ok(false);
        };
        let mut bytes = body.into_data_stream();
        while let Some(chunk) = bytes.next().await {
            file.write_all(&chunk.map_err(io::Error::other)?).await?;
        }
        file.flush().await?;
    }
    let path = part.to_owned();
    let sum = tokio::task::spawn_blocking(move || store::sha256_file(&path)).await??;
    if sum != t.sha256 {
        std::fs::remove_file(part)?;
        return Err(io::Error::other(format!("{} arrived damaged", t.name)));
    }
    Ok(true)
}

/// The answer's body; `None` when the hub doesn't know the transfer.
async fn ask(hub: &str, method: Method, path: &str) -> io::Result<Option<Body>> {
    let request = Request::builder().method(method).uri(path);
    let request = request.body(Body::empty()).map_err(io::Error::other)?;
    let answer = client::send(hub, request).await.map_err(io::Error::other)?;
    match answer.status() {
        s if s.is_success() => Ok(Some(Body::new(answer.into_body()))),
        s if s.as_u16() == 404 => Ok(None),
        s => Err(io::Error::other(format!("the hub answered {s}"))),
    }
}
