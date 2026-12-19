//! The thread's rows: the transcript's, then the rows after it: the prompt starting a turn (drawn as the echo that takes its
//! row), the live line while a turn runs, the background shells, the question it asks, and the
//! messages on their way, failed or queued.

use std::time::SystemTime;

use valerie_proto::Status;
use valerie_proto::agents::{Role, ToolState};

use super::live;
use super::state::Agents;
use super::steps::{self, Body, Row, SHELLS, Step};

/// Every row of the open conversation, top to bottom (before density's folding).
pub fn thread(state: &Agents, now: SystemTime) -> Vec<Row> {
    let messages = &state.messages;
    // First visit: show the list preview immediately. Keep its shortened text out of
    // the transcript, including the counts used to recognize a sent prompt's echo.
    if state.awaiting
        && messages.is_empty()
        && let Some(agent) = state.agent()
    {
        return steps::rows(&agent.last);
    }
    let mut rows = steps::rows(messages);
    if state.ask.is_some() {
        // the call it asks about is the ask card itself (iter-864 showed no running row)
        let asked = |r: &Row| matches!(&r.body, Body::Step(s) if s.state == ToolState::Running);
        while rows.last().is_some_and(asked) {
            rows.pop();
        }
    }
    let idle = !state.busy() || !state.arriving().is_empty();
    if idle && messages.last().is_some_and(|m| m.role == Role::Assistant) {
        // an idle agent's last reply has its foot (copy, redo) though no turn record ended it,
        // kept while the prompt answering it is on its way (its echo's rows hold the same)
        let body = steps::foot(messages, String::new());
        rows.push(Row {
            key: format!("ft:{}", messages.len()),
            body,
        });
    }
    // a chat not seen before comes whole: its "Working" alone at the top would jump down
    if !(state.awaiting && messages.is_empty()) {
        rows.extend(tail(state, now));
    }
    rows
}

/// The agent works as its status says (its turn, or its background shells still running): what
/// the thread draws as at work (the "Working" line and its shimmer, running steps' loaders, the
/// subagents and shells at work) follows this, never a stale stream.
pub(super) fn works(state: &Agents) -> bool {
    state.ask.is_none() && state.agent().is_some_and(|a| a.status == Status::Busy)
}

/// The rows after the transcript, top to bottom.
pub(super) fn tail(state: &Agents, now: SystemTime) -> Vec<Row> {
    let mut out = Vec::new();
    let mut push = |key: String, body| out.push(Row { key, body });
    // sent to an idle agent: the row its echo will be (`m:<index>`), above the live line, so
    // the echo takes it over where it stands
    let at = state.messages.len();
    for (i, text) in state.arriving().into_iter().enumerate() {
        push(format!("m:{}", at + i), Body::User(text));
    }
    // "Working" while it works as its status says (`works`) or a prompt just sent starts a turn;
    // the subagents still at work follow it, alone once the turn ended; none of it when idle
    let running = live::Running::of(&state.messages);
    let work = (works(state) || state.starting(now)).then(|| {
        let w = state.working.unwrap_or_default();
        let secs = state.working.map_or(0, |w| live::elapsed(&w, now));
        live::working(secs, w.tokens)
    });
    let at_work = works(state).then(|| running.agents());
    let line: Vec<String> = work.into_iter().chain(at_work).collect();
    let line: Vec<String> = line.into_iter().filter(|p| !p.is_empty()).collect();
    if state.ask.is_none() && !line.is_empty() {
        push("live".into(), Body::Quiet(line.join(" · ")));
    }
    if !running.shells.is_empty() && works(state) {
        let steps = running.shells.iter().filter_map(|m| {
            let t = m.tool.as_ref()?;
            Some(Step::new(m, &format!("bg:{}", t.id), t.kind, t.state))
        });
        let (summary, steps) = (running.shells(), steps.collect());
        push(SHELLS.into(), Body::Group { summary, steps });
    }
    if let Some(ask) = &state.ask {
        push(
            "ask".into(),
            Body::Ask(
                super::ask::typing(ask, state.typing.as_deref()),
                super::ask::waited(ask.since_ms, now),
            ),
        );
    }
    for (key, text, note) in state.unsent() {
        match note {
            Some(note) => push(key, Body::Unsent(text, note)),
            None => push(key, Body::User(text)),
        }
    }
    out
}

#[cfg(test)]
#[path = "tail_tests.rs"]
mod tests;
