//! Images for an agent: an upload kept in the agent's own Claude Code folder
//! (`projects/<cwd>/<session>/images/`), whose path the message then carries, and those
//! files served back for thumbnails.

use std::path::PathBuf;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use valerie_proto::images::{image_name, is_image_name, IMAGE_MAX};

use super::follow::transcript;
use crate::vault::file::write_atomic;
use crate::AppState;

type Refusal = (StatusCode, String);

/// `POST /agents/{pid}/images`, the raw bytes: 200 with the kept file's absolute path.
pub async fn upload(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    bytes: Bytes,
) -> Result<String, Refusal> {
    if bytes.len() > IMAGE_MAX {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "over 3 MB".into()));
    }
    let name = image_name(&bytes).ok_or((StatusCode::BAD_REQUEST, "not an image".into()))?;
    let dir = folder(&state, pid)?;
    let path = dir.join(&name);
    if !path.exists() {
        let kept = std::fs::create_dir_all(&dir).and_then(|()| write_atomic(&path, &bytes));
        kept.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    Ok(path.to_string_lossy().into_owned())
}

/// `GET /agents/{pid}/images/{name}`: an image kept for that agent.
pub async fn image(
    State(state): State<AppState>,
    Path((pid, name)): Path<(u32, String)>,
) -> Result<impl IntoResponse, Refusal> {
    if !is_image_name(&name) {
        return Err((StatusCode::BAD_REQUEST, "not an image name".into()));
    }
    let path = folder(&state, pid)?.join(&name);
    let bytes =
        std::fs::read(&path).map_err(|_| (StatusCode::NOT_FOUND, "no such image".into()))?;
    let kind = match name.rsplit('.').next() {
        Some("jpg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    Ok(([(header::CONTENT_TYPE, kind)], bytes))
}

/// The agent's image folder: beside its transcript, in the session's own folder.
fn folder(state: &AppState, pid: u32) -> Result<PathBuf, Refusal> {
    let sessions = state.sessions.borrow();
    let session = sessions
        .iter()
        .find(|s| s.pid == pid)
        .ok_or((StatusCode::NOT_FOUND, "no such agent".into()))?;
    let projects = state.config.claude_dir.join("projects");
    Ok(transcript(&projects, session)
        .with_extension("")
        .join("images"))
}
