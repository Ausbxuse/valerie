//! The model + effort pill's server side: an agent's `/model` picker read and switched for this
//! session only (`GET`/`POST /agents/{pid}/model`).

mod drive;
mod picker;
#[cfg(test)]
mod picker_tests;

use axum::extract::{Path, State};
use axum::Json;
use valerie_proto::models::{ModelChange, ModelSettings};

use axum::http::StatusCode;
use valerie_proto::launch::Runtime;

use super::answer::pane;
use super::list::Session;
use crate::AppState;
use drive::{Pane, Refusal};

/// The agent's pane, when it is Claude Code's (Codex's `/model` picker is another screen).
fn claude(state: &AppState, pid: u32) -> Result<(Session, String), Refusal> {
    let (session, pane) = pane(state, pid)?;
    if session.runtime == Runtime::Codex {
        let why = "Codex's model is chosen with /model in its terminal";
        return Err((StatusCode::CONFLICT, why.into()));
    }
    Ok((session, pane))
}

/// `GET /agents/{pid}/model`: 200 with the settings; 409 when the box holds a draft or the
/// picker can't be read.
pub async fn get(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
) -> Result<Json<ModelSettings>, Refusal> {
    let (session, pane) = claude(&state, pid)?;
    let at = Pane {
        session: &session,
        pane: &pane,
    };
    Ok(Json(at.settings(None).await?))
}

/// `POST /agents/{pid}/model` (`ModelChange`): 200 with the settings Claude confirms.
pub async fn set(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(change): Json<ModelChange>,
) -> Result<Json<ModelSettings>, Refusal> {
    let (session, pane) = claude(&state, pid)?;
    let at = Pane {
        session: &session,
        pane: &pane,
    };
    Ok(Json(at.settings(Some(&change)).await?))
}
