//! Editing an earlier prompt: Claude Code's own rewind (Esc Esc, the prompt, "Restore
//! conversation") driven from its screen, then the new words sent in its place.
//!
//! Each step waits for the screen it expects and stops otherwise, closing the menu again: keys
//! never go into a screen they weren't meant for.

use std::time::{Duration, Instant};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::{Edit, Send, Status};

use super::answer::pane;
use super::list::Session;
use super::send::send;
use super::tmux::{screen, tmux};
use crate::AppState;

type Refusal = (StatusCode, String);

/// How often a step looks at the pane again (tmux has no event for its text changing).
const LOOK: Duration = Duration::from_millis(80);
/// How many rows up the list is climbed before giving up.
const CLIMB: usize = 80;

/// The rewind list is open: its title over its "Restore the code and/or conversation" line.
pub fn listed(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().map(str::trim).collect();
    lines
        .windows(2)
        .any(|w| w[0] == "Rewind" && w[1].starts_with("Restore the code and/or conversation"))
}

/// The list's highlighted row (the last `❯` row below its title).
pub fn selected(screen: &str) -> Option<String> {
    let at = screen.find("Restore the code and/or conversation")?;
    let mut rows = screen[at..].lines().filter_map(|l| {
        let row = l.trim_start().strip_prefix('❯')?.trim();
        (!row.is_empty()).then(|| row.to_owned())
    });
    rows.next_back()
}

/// Whether the list's row is the prompt `was` (the row may be cut short with `…`).
pub fn same(row: &str, was: &str) -> bool {
    let (row, was) = (words(row), words(was));
    let head: String = was.chars().take(row.chars().count().max(12)).collect();
    !row.is_empty() && (was.starts_with(&row) || row.starts_with(&head))
}

/// The list is still open with `was` highlighted: the one check before keys change anything.
pub fn still(screen: &str, was: &str) -> bool {
    listed(screen) && selected(screen).is_some_and(|row| same(&row, was))
}

/// The confirmation's "N. Restore conversation" choice: its digit.
pub fn restore_key(screen: &str) -> Option<String> {
    if !screen.contains("Confirm you want to restore") {
        return None;
    }
    screen.lines().find_map(|l| {
        let l = l.trim().trim_start_matches('❯').trim();
        let (n, rest) = l.split_once(". ")?;
        let digit = n.len() == 1 && n.chars().all(|c| c.is_ascii_digit());
        (digit && rest.trim() == "Restore conversation").then(|| n.to_owned())
    })
}

fn words(text: &str) -> String {
    text.replace('…', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `POST /agents/{pid}/edit`: 204 once the new words are in the transcript; 409 when the
/// agent is asking or its list doesn't show the prompt (nothing changed then).
pub async fn edit(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(body): Json<Edit>,
) -> Result<StatusCode, Refusal> {
    if body.was.trim().is_empty() || body.text.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "which prompt, and its new words".into(),
        ));
    }
    let (session, pane) = pane(&state, pid)?;
    match session.turn() {
        Status::Waiting => return Err((StatusCode::CONFLICT, "the agent is asking".into())),
        Status::Busy => stop(&state, &session, &pane, pid).await?,
        _ => {}
    }
    let r = Rewind {
        session: &session,
        pane: &pane,
    };
    r.open().await?;
    if let Err(e) = r.restore(&body.was, body.nth).await {
        r.close().await;
        return Err(e);
    }
    if r.wait(|s| !listed(s) && restore_key(s).is_none(), 3.0)
        .await
        .is_none()
    {
        return Err((
            StatusCode::GATEWAY_TIMEOUT,
            "Claude is still restoring".into(),
        ));
    }
    // Restored, the old words are back in its box: Ctrl-c clears them.
    tokio::time::sleep(Duration::from_millis(300)).await;
    r.keys(&["C-c"]).await;
    let text = Send { text: body.text };
    send(State(state), Path(pid), Json(text)).await
}

/// Ctrl-c stops the running turn; refused when it is still at it after 8 s.
async fn stop(state: &AppState, session: &Session, pane: &str, pid: u32) -> Result<(), Refusal> {
    drop(tmux(session, &["send-keys", "-t", pane, "C-c"], None).await);
    let mut sessions = state.sessions.clone();
    let idle = async {
        loop {
            let busy = sessions
                .borrow_and_update()
                .iter()
                .any(|s| s.pid == pid && s.turn() == Status::Busy);
            if !busy {
                return Some(());
            }
            sessions.changed().await.ok()?;
        }
    };
    if let Ok(Some(())) = tokio::time::timeout(Duration::from_secs(8), idle).await {
        tokio::time::sleep(Duration::from_millis(300)).await;
        return Ok(());
    }
    Err((
        StatusCode::CONFLICT,
        "it didn't stop; nothing was changed".into(),
    ))
}

struct Rewind<'a> {
    session: &'a Session,
    pane: &'a str,
}

impl Rewind<'_> {
    async fn screen(&self) -> String {
        screen(self.session, self.pane).await.unwrap_or_default()
    }

    async fn keys(&self, names: &[&str]) {
        let mut args = vec!["send-keys", "-t", self.pane];
        args.extend_from_slice(names);
        drop(tmux(self.session, &args, None).await);
    }

    /// The screen once `test` passes on it, or `None` after `secs` seconds.
    async fn wait(&self, test: impl Fn(&str) -> bool, secs: f32) -> Option<String> {
        let end = Instant::now() + Duration::from_secs_f32(secs);
        loop {
            let s = self.screen().await;
            if test(&s) {
                return Some(s);
            }
            if Instant::now() > end {
                return None;
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    /// Esc Esc opens the list (vim mode's first Escape only leaves insert: tried again).
    async fn open(&self) -> Result<(), Refusal> {
        for _ in 0..3 {
            self.keys(&["Escape"]).await;
            tokio::time::sleep(Duration::from_millis(120)).await;
            self.keys(&["Escape"]).await;
            if self.wait(listed, 1.2).await.is_some() {
                return Ok(());
            }
        }
        Err((
            StatusCode::BAD_GATEWAY,
            "Claude's rewind didn't open; nothing was changed".into(),
        ))
    }

    /// Climbs from "(current)" to the `nth`-from-last row saying `was`, then restores there.
    async fn restore(&self, was: &str, nth: usize) -> Result<(), Refusal> {
        let (mut seen, mut prev) = (0, "(current)".to_owned());
        for _ in 0..CLIMB {
            self.keys(&["Up"]).await;
            let moved = self
                .wait(|s| selected(s).is_some_and(|r| r != prev), 1.5)
                .await;
            let Some(row) = moved.and_then(|s| selected(&s)) else {
                break;
            };
            if same(&row, was) {
                if seen == nth {
                    return self.confirm(was).await;
                }
                seen += 1;
            }
            prev = row;
        }
        let why = "that prompt isn't in Claude's list as shown here; nothing was changed";
        Err((StatusCode::CONFLICT, why.into()))
    }

    /// Enter on the highlighted row, only once the pane shows it is still `was`.
    async fn confirm(&self, was: &str) -> Result<(), Refusal> {
        if !still(&self.screen().await, was) {
            let why = "Claude's list moved off that prompt; nothing was changed";
            return Err((StatusCode::CONFLICT, why.into()));
        }
        self.keys(&["Enter"]).await;
        let shown = self.wait(|s| restore_key(s).is_some(), 2.0).await;
        let Some(key) = shown.as_deref().and_then(restore_key) else {
            let why = "Claude didn't offer to restore the conversation; nothing was changed";
            return Err((StatusCode::BAD_GATEWAY, why.into()));
        };
        self.keys(&["-l", &key]).await;
        Ok(())
    }

    /// Whatever went wrong, the menu is closed again.
    async fn close(&self) {
        for _ in 0..2 {
            let s = self.screen().await;
            if listed(&s) || s.contains("Confirm you want to restore") {
                self.keys(&["Escape"]).await;
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = " Rewind\n Restore the code and/or conversation to the point before…\n\n   \
        run the tests\n ❯ fix the drawer spring so it settles wit…\n   (current)\n";

    #[test]
    fn the_list_and_its_highlighted_row_are_read() {
        assert!(listed(LIST));
        assert!(!listed("> hello\n"));
        let row = selected(LIST).unwrap();
        assert_eq!(row, "fix the drawer spring so it settles wit…");
        assert!(same(
            &row,
            "fix the drawer spring so it settles without overshoot"
        ));
        assert!(!same(&row, "run the tests"));
        assert!(!same("", "anything"));
        assert!(still(
            LIST,
            "fix the drawer spring so it settles without overshoot"
        ));
        assert!(!still(LIST, "run the tests"));
        assert!(!still("> fix the drawer spring\n", "fix the drawer spring"));
    }

    #[test]
    fn the_restore_conversation_choice_is_found() {
        let s = " Confirm you want to restore to the point before…\n ❯ 1. Restore code and conversation\n   2. Restore conversation\n   3. Restore code\n";
        assert_eq!(restore_key(s).as_deref(), Some("2"));
        assert_eq!(restore_key("2. Restore conversation"), None);
    }
}
