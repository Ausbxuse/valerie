//! An ended agent: a one-line note in the composer's place, and `R` or a click on it resumes it
//! (`claude --resume` of its newest session in its folder, on its host, through the launch route).

use gpui::{AppContext, Context, InteractiveElement, ParentElement, StatefulInteractiveElement};
use gpui::{Div, Styled, Window, div, px};
use valerie_proto::Agent;
use valerie_proto::past::{Past, Pasts};

use super::thread::column;
use super::view::AgentsView;
use crate::theme::{Theme, size};
use crate::{client, fonts, picker};

/// The session an ended agent resumes: the newest one in its folder on its host. Folders compare
/// as Claude Code names their project folder (a transcript without a cwd line reads back lossy).
pub fn pick<'a>(pasts: &'a [Past], agent: &Agent) -> Option<&'a Past> {
    let host = |p: &Past| p.host == agent.host || p.host.is_empty() || agent.host.is_empty();
    let dir = |cwd: &str| cwd.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    pasts
        .iter()
        .filter(|p| dir(&p.cwd) == dir(&agent.cwd) && host(p))
        .max_by_key(|p| p.updated)
}

/// Resumes `agent`'s last session in the folder it ran in: the agent it became once listed; blocks.
fn resume(agent: &Agent) -> Result<Option<valerie_proto::AgentId>, String> {
    let body = client::get(&valerie_proto::past::find(""))?;
    let pasts: Pasts = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let past = pick(&pasts.items, agent).ok_or(format!("no past session in {}", agent.cwd))?;
    let past = Past {
        cwd: agent.cwd.clone(),
        ..past.clone()
    };
    picker::past::resume(&past)
}

impl AgentsView {
    /// Under the thread: the composer, or the note while the open agent has ended (the keys go
    /// to the thread then, for `R`).
    pub(super) fn foot(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.state.ended.is_none() {
            return self.composer_el(cx);
        }
        if self.composer.read(cx).focus_handle().is_focused(window) {
            window.focus(&self.thread_focus, cx);
        }
        self.ended_el(theme, cx)
    }

    fn ended_el(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let note = div()
            .id("agent-ended")
            .py(px(size::BUBBLE_PAD_Y()))
            .font_family(fonts::SANS)
            .text_size(px(size::SMALL().0 / size::scale()))
            .text_color(theme.text_2)
            .cursor_pointer()
            .child("This agent ended — R to resume")
            .on_click(cx.listener(|this, _, _, cx| this.resume_ended(cx)));
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .child(column(note))
    }

    /// The open agent isn't listed: shown as ended, as the session saved it (a restored window).
    pub fn show_ended(&mut self, agent: Agent, cx: &mut Context<Self>) {
        if self.state.open == Some(agent.id()) && self.state.agent().is_none() {
            self.state.ended = Some(agent);
            cx.notify();
        }
    }

    /// `R` or a click on the note: resumes the ended agent and opens it once listed.
    pub(super) fn resume_ended(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.state.ended.clone() else {
            return;
        };
        self.say("resuming…");
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { resume(&agent) }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(Some(id)) => this.follow(id, cx),
                    Ok(None) => this.say("resumed in a new window"),
                    Err(why) => this.say(&format!("not resumed: {why}")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::Status;

    fn past(session: &str, cwd: &str, host: &str, updated: u64) -> Past {
        let (session, cwd, host) = (session.into(), cwd.into(), host.into());
        Past {
            session,
            cwd,
            host,
            updated,
            ..Past::default()
        }
    }

    #[test]
    fn it_resumes_the_newest_session_in_its_folder_on_its_host() {
        let agent = Agent {
            host: "hub1".into(),
            pid: 7,
            name: "a".into(),
            cwd: "/p".into(),
            status: Status::Idle,
            last: Vec::new(),
        };
        let pasts = [
            past("old", "/p", "hub1", 1),
            past("new", "/p", "hub1", 9),
            past("other", "/q", "hub1", 99),
            past("elsewhere", "/p", "gpu-001", 50),
            past("lossy", "/p", "hub1", 5),
        ];
        assert_eq!(
            pick(&pasts, &agent).map(|p| p.session.as_str()),
            Some("new")
        );
        assert!(pick(&pasts[2..3], &agent).is_none());
    }
}
