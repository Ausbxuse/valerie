//! Answering the agent and stopping it, in its tmux pane: `answer` types the number of one of
//! the choices on screen, `interrupt` presses Escape. `asked` reads the question on screen.

use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::agents::SUBMIT;
use valerie_proto::launch::Runtime;
use valerie_proto::{Answer, Ask, Status};

use super::ask;
use super::list::Session;
use super::send::paste;
use super::tmux::{screen, tmux};
use crate::AppState;

/// Claude Code draws its prompt just after it marks the session waiting.
const DRAWN: Duration = Duration::from_millis(250);
const LOOKS: u32 = 8;

type Refusal = (StatusCode, String);

/// `POST /agents/{pid}/answer {key, text}`: 200 once typed, with the question on screen after it
/// (`null` when none: a ticked box or the next question of several shows at once); 409 when the
/// agent isn't asking or the key isn't one of the choices on screen.
pub async fn answer(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(body): Json<Answer>,
) -> Result<Json<Option<Ask>>, Refusal> {
    let (session, pane) = pane(&state, pid)?;
    if session.agent().status != Status::Waiting {
        return Err((StatusCode::CONFLICT, "the agent isn't asking".into()));
    }
    let shown = screen(&session, &pane)
        .await
        .and_then(|s| read(&session, &s));
    let presses = shown.and_then(|a| presses(&a, &body.key, body.text.trim()));
    let presses = presses.ok_or((StatusCode::CONFLICT, "no such choice on screen".into()))?;
    for press in presses {
        let done = match press {
            Press::Keys(keys) if keys.is_empty() => Some(()),
            Press::Keys(keys) => {
                let mut args = vec!["send-keys", "-t", &pane];
                args.extend(keys.iter().map(String::as_str));
                tmux(&session, &args, None).await.map(drop)
            }
            Press::Words(text) => {
                paste(&session, &pane, &text).await;
                Some(())
            }
            Press::Settle => {
                tokio::time::sleep(OPENS).await;
                Some(())
            }
        };
        done.ok_or((StatusCode::BAD_GATEWAY, "tmux failed".into()))?;
    }
    tokio::time::sleep(DRAWN).await;
    Ok(Json(
        screen(&session, &pane)
            .await
            .and_then(|s| read(&session, &s)),
    ))
}

/// One step of answering in the pane.
#[derive(Debug, PartialEq)]
enum Press {
    /// Keys by tmux's names ("Down", "Enter") or a choice's number.
    Keys(Vec<String>),
    /// The user's own words, pasted.
    Words(String),
    /// Wait while a free-text choice opens its field.
    Settle,
}

/// How long a free-text choice takes to open its field.
const OPENS: Duration = Duration::from_millis(500);

/// How to answer `key` (with `text` for a free-text choice) on this question, as iter-864's hub
/// did: a number picks (or, where several may be ticked, ticks) its choice; Submit and a
/// free-text row in a question taking several are reached with the arrows from the cursor;
/// a free-text choice opens a field where the words go, then Enter (or Down to Submit, Enter).
/// `None`: no such choice, or words for a choice that takes none.
fn presses(ask: &Ask, key: &str, text: &str) -> Option<Vec<Press>> {
    let at = ask.choices.iter().position(|c| c.key == key)?;
    let choice = &ask.choices[at];
    if choice.typed == text.is_empty() {
        return None;
    }
    let keys = |k: &[&str]| Press::Keys(k.iter().map(|k| k.to_string()).collect());
    let several = ask.choices.iter().any(|c| c.checked.is_some());
    let arrows = || {
        let (arrow, n) = match at.checked_sub(ask.selected) {
            Some(n) => ("Down", n),
            None => ("Up", ask.selected - at),
        };
        Press::Keys(vec![arrow.to_owned(); n])
    };
    let words = || Press::Words(text.to_owned());
    Some(match (several, key == SUBMIT, choice.typed) {
        (true, true, _) => vec![arrows(), keys(&["Enter"])],
        (true, false, true) => vec![arrows(), Press::Settle, words(), keys(&["Down", "Enter"])],
        (false, _, true) => vec![keys(&["-l", key]), Press::Settle, words(), keys(&["Enter"])],
        _ => vec![keys(&["-l", key])],
    })
}

/// `POST /agents/{pid}/interrupt`: Escape in the pane, Claude Code's interrupt; 204.
pub async fn interrupt(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
) -> Result<StatusCode, Refusal> {
    let (session, pane) = pane(&state, pid)?;
    let pressed = tmux(&session, &["send-keys", "-t", &pane, "Escape"], None).await;
    pressed
        .map(|_| StatusCode::NO_CONTENT)
        .ok_or((StatusCode::BAD_GATEWAY, "tmux failed".into()))
}

/// The question on the agent's screen. `drawing`: it just started waiting, so look again a
/// few times while Claude Code draws the prompt.
pub async fn asked(session: &Session, drawing: bool) -> Option<Ask> {
    let pane = session.pane()?;
    let looks = if drawing { LOOKS } else { 1 };
    for look in 1..=looks {
        if let Some(ask) = screen(session, pane).await.and_then(|s| read(session, &s)) {
            return Some(ask);
        }
        if look < looks {
            tokio::time::sleep(DRAWN).await;
        }
    }
    None
}

/// The question on this agent's screen, read as its program draws it.
fn read(session: &Session, screen: &str) -> Option<Ask> {
    match session.runtime {
        Runtime::Claude => ask::read(screen),
        Runtime::Codex => super::codex::screen::asked(screen),
    }
}

pub(super) fn pane(state: &AppState, pid: u32) -> Result<(Session, String), Refusal> {
    let sessions = state.sessions.borrow();
    let session = sessions.iter().find(|s| s.pid == pid);
    let session = session.ok_or((StatusCode::NOT_FOUND, "no such agent".into()))?;
    let pane = session
        .pane()
        .ok_or((StatusCode::CONFLICT, "not in tmux".into()))?;
    Ok((session.clone(), pane.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::Choice;

    #[test]
    fn answers_become_keys_as_the_question_takes_them() {
        let choice = |key: &str, checked: Option<bool>, typed: bool| Choice {
            key: key.into(),
            checked,
            typed,
            ..Choice::default()
        };
        let one = Ask {
            choices: vec![choice("1", None, false), choice("2", None, true)],
            ..Ask::default()
        };
        let keys = |k: &[&str]| Press::Keys(k.iter().map(|k| k.to_string()).collect());
        let words = || Press::Words("Mango".into());
        assert_eq!(presses(&one, "1", ""), Some(vec![keys(&["-l", "1"])]));
        let typed = vec![keys(&["-l", "2"]), Press::Settle, words(), keys(&["Enter"])];
        assert_eq!(presses(&one, "2", "Mango"), Some(typed));
        assert_eq!(presses(&one, "2", ""), None);
        assert_eq!(presses(&one, "1", "Mango"), None);
        assert_eq!(presses(&one, "9", ""), None);

        let several = Ask {
            choices: vec![
                choice("1", Some(false), false),
                choice("2", Some(true), false),
                choice("3", Some(false), true),
                choice(SUBMIT, None, false),
                choice("4", None, false),
            ],
            selected: 1,
            ..Ask::default()
        };
        assert_eq!(presses(&several, "1", ""), Some(vec![keys(&["-l", "1"])]));
        let submit = vec![keys(&["Down", "Down"]), keys(&["Enter"])];
        assert_eq!(presses(&several, SUBMIT, ""), Some(submit));
        let typed = vec![
            keys(&["Down"]),
            Press::Settle,
            words(),
            keys(&["Down", "Enter"]),
        ];
        assert_eq!(presses(&several, "3", "Mango"), Some(typed));
        let from_chat = Ask {
            selected: 4,
            ..several
        };
        let up = vec![keys(&["Up"]), keys(&["Enter"])];
        assert_eq!(presses(&from_chat, SUBMIT, ""), Some(up));
    }
}
