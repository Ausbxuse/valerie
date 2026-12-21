//! The agents state's sending: the composer's words to the open agent, one message on its way
//! at a time, the rest held and sent in turn once it lands or the agent's turn ends; each one's
//! bubble kept from Enter until the transcript echoes it (or the queue lists it).

use std::time::{Duration, SystemTime};

use valerie_proto::agents::Role;

use super::super::bubble::Note;
use super::{ASKING, Agents, Do, Pending};

/// How long a prompt sent to an idle agent shows "Working" before its status says so.
const STARTING: Duration = Duration::from_secs(10);

impl Agents {
    /// The composer's text, to send to the open agent; one message is on its way at a time.
    pub fn submit(&mut self, text: String) -> Do {
        if self.restoring.is_some() {
            return Do::Refuse("waiting for the agent list");
        }
        let busy = self.retry_receipt.is_some()
            || self.pending.as_ref().is_some_and(|p| p.failed.is_none());
        let typing = self.typing.clone().filter(|_| self.ask.is_some());
        if let (Some(id), Some(key)) = (self.open.clone(), typing) {
            return Do::Write(id, key, text);
        }
        if self.open.is_some() && self.ask.is_some() {
            return Do::Refuse(ASKING);
        }
        match self.open.clone() {
            Some(_) if busy && !text.trim().is_empty() => {
                self.held.push(text);
                Do::Hold
            }
            Some(id) if !text.trim().is_empty() => {
                let idle = !self.busy();
                if idle {
                    self.starting = Some((SystemTime::now(), self.messages.len()));
                }
                self.confirmed = false;
                self.pending = Some(Pending {
                    text: text.clone(),
                    failed: None,
                    idle,
                    users: self.users(),
                    queue: self.queued.len(),
                });
                Do::Send(id, text)
            }
            _ => Do::Nothing,
        }
    }

    /// The send's answer: a failed send keeps its bubble with the reason (a resend replaces
    /// it), one refused while the agent works is held (`Hold`) and sent when its turn ends
    /// (`retry`), as iter-864's receipt; a landed one sends the next held prompt.
    pub fn sent(&mut self, outcome: Result<(), String>) -> Do {
        // The stream can win the race with a failed HTTP response.
        let confirmed = std::mem::take(&mut self.confirmed);
        match if confirmed { Ok(()) } else { outcome } {
            Ok(()) => {
                // its bubble stays until the transcript echoes it (or the queue lists it)
                let landed = self.pending.take().filter(|_| !confirmed);
                self.landed.extend(landed);
            }
            Err(_) if self.busy() && self.pending.is_some() => {
                let pending = self.pending.take().expect("checked above");
                self.held.insert(0, pending.text.clone());
                self.retry_receipt = Some(pending);
                self.starting = None;
                return Do::Hold;
            }
            Err(why) => {
                if let Some(pending) = &mut self.pending {
                    pending.failed = Some(why);
                }
                self.starting = None;
                return Do::Nothing;
            }
        }
        match self.ask.is_none() && !self.held.is_empty() {
            true => {
                let next = self.held.remove(0);
                self.submit(next)
            }
            false => Do::Nothing,
        }
    }

    /// The first held prompt, once the agent is free to take it (its turn ended, nothing on
    /// its way, no question).
    pub fn retry(&mut self) -> Do {
        let free = !self.busy() && self.pending.is_none() && self.ask.is_none();
        match free && !self.held.is_empty() {
            true => {
                self.retry_receipt = None;
                let next = self.held.remove(0);
                self.submit(next)
            }
            false => Do::Nothing,
        }
    }

    /// The words sent while it was idle, on their way to the transcript: the turn's first bubble,
    /// drawn as the echo that takes its place (above the live line, no note).
    pub fn arriving(&self) -> Vec<String> {
        self.shown(true).map(|p| p.text.clone()).collect()
    }

    /// The user's words it hasn't taken, keyed, in the order sent: its queue (oldest first), the
    /// ones sent while it worked and not yet listed (a failed one with its reason), then the
    /// held ones (`arriving` aside).
    pub fn unsent(&self) -> Vec<(String, String, Option<Note>)> {
        let queued = |i, t: &String| (format!("q:{i}"), t.clone(), Some(Note::Queued));
        let mut out: Vec<_> = self
            .queued
            .iter()
            .enumerate()
            .map(|(i, t)| queued(i, t))
            .collect();
        for (i, p) in self.shown(false).enumerate() {
            let key = match self.pending.as_ref() == Some(p) {
                true => "pending".into(),
                false => format!("l:{i}"),
            };
            out.push((key, p.text.clone(), p.failed.clone().map(Note::Failed)));
        }
        let after = self.queued.len();
        out.extend(
            self.held
                .iter()
                .enumerate()
                .map(|(i, t)| queued(after + i, t)),
        );
        out
    }

    /// A turn the prompt just sent to an idle agent starts, before its status says so: until
    /// its first answer, its status, a question, a failure, or `STARTING`.
    pub fn starting(&self, now: SystemTime) -> bool {
        let fresh = |t: &SystemTime| now.duration_since(*t).unwrap_or_default() < STARTING;
        self.ask.is_none() && self.starting.as_ref().is_some_and(|(t, _)| fresh(t))
    }

    /// When `starting` runs out.
    pub fn starting_ends(&self) -> Option<SystemTime> {
        self.starting.map(|(t, _)| t + STARTING)
    }

    /// After each event: the echoed or queued bubbles go; a turn that started (an answer, its
    /// status, a question) ends `starting`.
    pub(super) fn settle(&mut self) {
        let (landed, echoed) = self.echoed();
        self.confirmed |= echoed
            || self
                .pending
                .as_ref()
                .is_some_and(|p| p.listed(&self.queued));
        self.landed.drain(..landed);
        if self.retry_receipt.as_ref().is_some_and(|p| {
            p.listed(&self.queued)
                || self
                    .user_messages()
                    .skip(p.users)
                    .any(|m| same(&m.text, &p.text))
        }) {
            self.retry_receipt = None;
            self.held.remove(0);
        }
        self.landed.retain(|p| !p.listed(&self.queued));
        let answered = |(_, at): &(SystemTime, usize)| {
            let after = self.messages.get(*at..).unwrap_or_default();
            after.iter().any(|m| m.role != Role::User)
        };
        if self.busy() || self.ask.is_some() || self.starting.as_ref().is_some_and(answered) {
            self.starting = None;
        }
    }

    /// The unechoed bubbles: those starting a turn (`idle`: sent while idle and not failed), or
    /// the others.
    fn shown(&self, idle: bool) -> impl Iterator<Item = &Pending> {
        let pending = self.pending.as_ref().filter(|_| !self.confirmed);
        let all = self.landed.iter().chain(pending);
        all.filter(move |p| idle == (p.idle && p.failed.is_none()))
    }

    /// How many of `landed` (oldest first) the transcript has echoed, and whether the one on its
    /// way is echoed too: each sent message's echo is a user message after those it had, the
    /// next one each.
    fn echoed(&self) -> (usize, bool) {
        let users = self.users();
        let mut need = 0;
        let mut count = 0;
        for p in &self.landed {
            need = (need + 1).max(p.users + 1);
            if users < need {
                return (count, false);
            }
            count += 1;
        }
        let pending = self.pending.as_ref().filter(|p| p.failed.is_none());
        let echoed = pending.is_some_and(|p| users >= (need + 1).max(p.users + 1));
        (count, echoed)
    }

    fn user_messages(&self) -> impl Iterator<Item = &valerie_proto::Message> {
        self.messages
            .iter()
            .filter(|m| m.role == Role::User && m.from.is_empty())
    }

    fn users(&self) -> usize {
        self.user_messages().count()
    }
}

impl Pending {
    /// Only entries added after this send can acknowledge it.
    fn listed(&self, queue: &[String]) -> bool {
        self.failed.is_none() && queue.iter().skip(self.queue).any(|q| same(q, &self.text))
    }
}

fn same(a: &str, b: &str) -> bool {
    // The server appends upload paths after the desktop has recorded the typed caption.
    a.split_whitespace().eq(b.split_whitespace())
        || (a.contains(valerie_proto::images::IMAGE_HEADER)
            && valerie_proto::images::attached_images(a)
                .0
                .split_whitespace()
                .eq(b.split_whitespace()))
}

#[cfg(test)]
#[path = "state_send_tests.rs"]
mod tests;
