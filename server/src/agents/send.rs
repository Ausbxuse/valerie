//! Sending a message: types it into the agent's tmux pane as if the user had, and confirms it
//! reached the transcript. `Delivery` decides each step; `send` carries them out.

use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::launch::Runtime;
use valerie_proto::{Message, Role, Send, Status};

use super::follow::{follow, Update};
use super::list::Session;
use super::tmux::{screen, tmux};
use super::transcript::Entry;
use crate::AppState;

/// Claude Code folds a paste into its input; an Enter arriving before that is lost.
const SETTLE: Duration = Duration::from_millis(300);
const CONFIRM: Duration = Duration::from_secs(3);
const ENTERS: u8 = 3;

#[derive(Debug, PartialEq)]
pub enum Step {
    /// Copy mode would swallow the Enter.
    LeaveCopyMode,
    Paste,
    Settle,
    Enter,
    /// Wait for the prompt in the transcript, up to `CONFIRM`.
    Confirm,
    /// Read the pane: is the text still sitting in the input box?
    Look,
    Done(bool),
}

/// Paste once, then press Enter until the prompt lands; never paste twice.
#[derive(Default)]
pub struct Delivery {
    enters: u8,
}

impl Delivery {
    pub fn start(&mut self, in_copy_mode: bool) -> Vec<Step> {
        self.enters = 1;
        let leave = in_copy_mode.then_some(Step::LeaveCopyMode);
        leave
            .into_iter()
            .chain([Step::Paste, Step::Settle, Step::Enter, Step::Confirm])
            .collect()
    }

    pub fn confirmed(&mut self) -> Vec<Step> {
        vec![Step::Done(true)]
    }

    pub fn timed_out(&mut self) -> Vec<Step> {
        vec![Step::Look]
    }

    pub fn looked(&mut self, still_in_input: bool) -> Vec<Step> {
        if still_in_input && self.enters < ENTERS {
            self.enters += 1;
            vec![Step::Enter, Step::Confirm]
        } else {
            vec![Step::Done(false)]
        }
    }
}

/// `POST /agents/{pid}/send`: 204 once the prompt is in the transcript.
pub async fn send(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(body): Json<Send>,
) -> Result<StatusCode, (StatusCode, String)> {
    let session = state
        .sessions
        .borrow()
        .iter()
        .find(|s| s.pid == pid)
        .cloned();
    let session = session.ok_or((StatusCode::NOT_FOUND, "no such agent".into()))?;
    if session.agent().status == Status::Waiting {
        return Err((StatusCode::CONFLICT, "the agent is asking something".into()));
    }
    let pane = session
        .pane()
        .ok_or((StatusCode::CONFLICT, "not in tmux".into()))?
        .to_owned();
    let text = body.text.trim().to_owned();
    if session.runtime == Runtime::Codex && session.agent().status == Status::Busy {
        return super::codex::send::queue(&session, &pane, &text).await;
    }
    let transcript = follow(&state, pid);
    deliver(&session, &pane, &text, transcript).await
}

/// Pastes `text` into the agent's pane and presses Enter until its transcript holds it
/// (`Delivery`: Enter retried only while the text sits in the box), out of copy mode first.
async fn deliver(
    session: &Session,
    pane: &str,
    text: &str,
    mut transcript: tokio::sync::mpsc::Receiver<Update>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut delivery = Delivery::default();
    let mut before = None;
    let in_mode = tmux(
        session,
        &["display", "-p", "-t", pane, "#{pane_in_mode}"],
        None,
    )
    .await;
    let mut steps = delivery.start(in_mode.is_some_and(|m| m.trim() == "1"));
    while !steps.is_empty() {
        for step in std::mem::take(&mut steps) {
            match step {
                Step::LeaveCopyMode => {
                    drop(tmux(session, &["send-keys", "-t", pane, "-X", "cancel"], None).await)
                }
                Step::Paste => paste(session, pane, text).await,
                Step::Settle => tokio::time::sleep(SETTLE).await,
                Step::Enter => drop(tmux(session, &["send-keys", "-t", pane, "Enter"], None).await),
                Step::Confirm => {
                    match tokio::time::timeout(CONFIRM, landed(&mut transcript, text, &mut before))
                        .await
                    {
                        Ok(()) => steps = delivery.confirmed(),
                        Err(_) => steps = delivery.timed_out(),
                    }
                }
                Step::Look => {
                    let shown = screen(session, pane).await;
                    steps = delivery.looked(shown.is_some_and(|s| shows(&s, text)));
                }
                Step::Done(true) => return Ok(StatusCode::NO_CONTENT),
                Step::Done(false) => {
                    let why = "it didn't take the message";
                    return Err((StatusCode::GATEWAY_TIMEOUT, why.into()));
                }
            }
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn paste(session: &Session, pane: &str, text: &str) {
    let buffer = format!("valerie-{}", session.pid);
    let _ = tmux(session, &["load-buffer", "-b", &buffer, "-"], Some(text)).await;
    let _ = tmux(
        session,
        &["paste-buffer", "-p", "-d", "-b", &buffer, "-t", pane],
        None,
    )
    .await;
}

/// Resolves when the transcript shows this prompt, typed or queued; `before` carries across
/// Enter retries.
async fn landed(
    transcript: &mut tokio::sync::mpsc::Receiver<Update>,
    text: &str,
    before: &mut Option<usize>,
) {
    let want = squash(text);
    while let Some(update) = transcript.recv().await {
        if shown(&update, &want, before) {
            return;
        }
    }
    std::future::pending().await
}

/// Whether `update` holds the prompt `want`. The first `Reset` is the conversation before it
/// was sent (`before`: how often it held the prompt then); a later one (a first prompt creates
/// the transcript, which the follow reads whole) shows it when it holds it more often.
fn shown(update: &Update, want: &str, before: &mut Option<usize>) -> bool {
    // what landed may carry words typed after the paste ("…</pasted_content>\n\nk"): a long
    // enough prompt is found at the message's start
    let typed = |m: &Message| {
        let said = squash(&m.text);
        m.role == Role::User && (said == want || (want.len() >= 16 && said.starts_with(want)))
    };
    match update {
        Update::Reset(messages) => {
            let now = messages.iter().filter(|m| typed(m)).count();
            now > *before.get_or_insert(now)
        }
        Update::Entries(entries) => entries.iter().any(|e| match e {
            Entry::Said(m) => typed(m),
            Entry::Queue(queued) => queued.iter().any(|t| squash(t) == want),
            Entry::Result(..) | Entry::Tokens(_) => false,
        }),
        Update::Events(_) => false,
    }
}

/// The pane's last lines hold the start of the text (the input box wraps it).
fn shows(screen: &str, text: &str) -> bool {
    let start: String = squash(text).chars().take(24).collect();
    let bottom: Vec<&str> = screen.lines().rev().take(12).collect();
    let bottom: String = bottom.into_iter().rev().collect::<Vec<_>>().join(" ");
    squash(&bottom).contains(&start)
}

pub(super) fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_is_retried_but_the_text_is_pasted_once() {
        let mut d = Delivery::default();
        assert_eq!(d.start(true)[..2], [Step::LeaveCopyMode, Step::Paste]);
        assert_eq!(d.timed_out(), [Step::Look]);
        assert_eq!(d.looked(true), [Step::Enter, Step::Confirm]);
        assert_eq!(d.looked(true), [Step::Enter, Step::Confirm]);
        assert_eq!(d.looked(true), [Step::Done(false)]);
        let mut d = Delivery::default();
        assert_eq!(
            d.start(false),
            [Step::Paste, Step::Settle, Step::Enter, Step::Confirm]
        );
        assert_eq!(d.looked(false), [Step::Done(false)]);
        assert_eq!(d.confirmed(), [Step::Done(true)]);
    }

    #[test]
    fn a_prompt_counts_once_beyond_the_conversation_it_was_sent_into() {
        let said = |t: &str| Message::said(Role::User, t);
        let reset = |ts: &[&str]| Update::Reset(ts.iter().map(|t| said(t)).collect());
        let mut before = None;
        assert!(!shown(&reset(&["hi"]), "hi", &mut before));
        assert!(!shown(&reset(&["hi"]), "hi", &mut before));
        assert!(shown(&reset(&["hi", "hi"]), "hi", &mut before));
        let mut fresh = None;
        assert!(!shown(&reset(&[]), "hi", &mut fresh));
        assert!(shown(&reset(&["hi"]), "hi", &mut fresh));
        let line = Update::Entries(vec![Entry::Said(said("a  b"))]);
        assert!(shown(&line, "a b", &mut None));
        assert!(!shown(&Update::Events(Vec::new()), "a b", &mut None));
        let typed_after = Update::Entries(vec![Entry::Said(said("restart the build please\n\nk"))]);
        assert!(
            shown(&typed_after, "restart the build please", &mut None),
            "words typed after"
        );
        let short = Update::Entries(vec![Entry::Said(said("ok then"))]);
        assert!(
            !shown(&short, "ok", &mut None),
            "a short prompt must match whole"
        );
    }

    #[test]
    fn the_input_box_is_found_in_the_pane() {
        let screen =
            "reply\n───\n❯ Valerie desktop test: reply\n  with one short sentence\n───\n  INSERT";
        assert!(shows(
            screen,
            "Valerie desktop test: reply with one short sentence"
        ));
        assert!(!shows(screen, "something else entirely"));
    }
}
