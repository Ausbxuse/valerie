//! What the agents feature knows: the agent list, which agent is open, its conversation, and the
//! message on its way. A state machine without I/O: events and clicks in, what to do out.

use valerie_proto::agents::{SUBAGENT_STEPS, Tool, ToolState};
use valerie_proto::{Agent, AgentId, Ask, Event, Message, Status, Working};

#[derive(Default)]
pub struct Agents {
    pub list: Vec<Agent>,
    /// The machines the server lists, and which are up.
    pub hosts: Vec<valerie_proto::Host>,
    /// The agent shown; nothing opens until the user picks one.
    pub open: Option<AgentId>,
    pub messages: Vec<Message>,
    pub pending: Option<Pending>,
    /// Sent messages the transcript hasn't echoed yet (nor the queue listed), oldest first.
    pub landed: Vec<Pending>,
    /// A prompt sent while it was idle starts a turn: when, and how many messages it had then
    /// (`Agents::starting`).
    pub starting: Option<(std::time::SystemTime, usize)>,
    /// The question it waits on, and the choice Enter would take (moved with j/k).
    pub ask: Option<Ask>,
    pub ask_at: usize,
    /// The free-text choice the composer's words will answer, once picked.
    pub typing: Option<String>,
    /// Prompts typed while it was busy, which it hasn't taken yet.
    pub queued: Vec<String>,
    /// Prompts typed while another was on its way, sent in turn once it lands.
    pub held: Vec<String>,
    /// Only the first held entry may already have reached the agent despite a timeout.
    pub(super) retry_receipt: Option<Pending>,
    /// A queue entry can disappear again before the POST returns.
    pub(super) confirmed: bool,
    /// The turn in progress.
    pub working: Option<Working>,
    /// The open agent, gone from the list: its conversation stays, shown as ended.
    pub ended: Option<Agent>,
    /// Saved identity until this host has supplied its first list.
    pub(super) restoring: Option<Agent>,
    pub(super) listed: bool,
    /// What is shown is from memory (`seen`), or nothing: the server's answer, a `Reset`, is
    /// still to come and replaces all of it.
    pub awaiting: bool,
    /// Each agent shown before, as it was left: shown at once when it is opened again, until the
    /// server's answer, and on the overview's cards.
    pub(super) seen: std::collections::HashMap<AgentId, Left>,
}

/// A conversation as it was left.
#[derive(Clone, Default)]
pub(super) struct Left {
    messages: Vec<Message>,
    queued: Vec<String>,
    ask: Option<Ask>,
    working: Option<Working>,
}

/// How many of a left agent's last messages `seen` keeps: as many as the server opens with, so
/// its answer changes nothing on screen.
pub(super) const SEEN: usize = 200;

/// A sent message the transcript hasn't confirmed yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub text: String,
    /// Why it didn't land, once it didn't.
    pub failed: Option<String>,
    /// Sent while it was idle: it starts the turn, its bubble above the live line.
    pub idle: bool,
    /// The user's messages the transcript held when it was sent (its echo is a later one).
    pub users: usize,
    /// The queue's length when it was sent (its listing is a later entry).
    pub queue: usize,
}

/// What the caller has to do next.
#[derive(Debug, PartialEq)]
pub enum Do {
    Nothing,
    /// Follow this agent's conversation (dropping the previous stream).
    Follow(AgentId),
    Send(AgentId, String),
    /// Held until the message on its way lands (`held`), then sent.
    Hold,
    /// Escape in the agent's pane: stop its turn.
    Interrupt(AgentId),
    /// Pick the asked choice with this key.
    Answer(AgentId, String),
    /// The free-text choice with this key was picked: the composer's next words answer it.
    Type(String),
    /// Answer the free-text choice with this key in these words.
    Write(AgentId, String, String),
    /// Not sent, for this reason (the words stay in the composer).
    Refuse(&'static str),
}

/// The words sent while it asks, unless a free-text choice was picked (iter-864's send.rs).
pub const ASKING: &str = "it is asking something: answer above (1–9, or j/k and Enter)";

impl Agents {
    pub fn apply(&mut self, event: Event) {
        self.take(event);
        self.settle();
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Agents(list) => self.update_list(list),
            Event::Reset(messages) => {
                self.messages = messages;
                if std::mem::take(&mut self.awaiting) {
                    // told again after it, when there are any
                    self.queued.clear();
                    (self.ask, self.working) = (None, None);
                }
            }
            Event::Message(message) => self.messages.push(message),
            Event::ToolDone { id, state, output } => {
                if let Some(tool) = self.tool(&id) {
                    // only a shell gone to the background answers and still runs
                    tool.background |= state == ToolState::Running;
                    if let Some(file) = valerie_proto::shell::output_file(&output) {
                        file.clone_into(&mut tool.output_file);
                    }
                    tool.state = state;
                    tool.output = output;
                }
            }
            Event::Ask(ask) => {
                let ask = ask.map(super::ask::shown);
                self.ask_at = ask.as_ref().map_or(0, |a| a.selected);
                self.typing = None;
                self.ask = ask;
            }
            Event::Queued(queued) => self.queued = queued,
            Event::Working(working) => self.working = working,
            Event::Step { parent, message } => {
                if let Some(sub) = self.tool(&parent).and_then(|t| t.subagent.as_mut()) {
                    sub.steps.push(message);
                    let over = sub.steps.len().saturating_sub(SUBAGENT_STEPS);
                    sub.steps.drain(..over);
                }
            }
            Event::SubagentDone { parent } => {
                if let Some(sub) = self.tool(&parent).and_then(|t| t.subagent.as_mut()) {
                    sub.running = false;
                }
            }
            Event::Hosts(hosts) => self.hosts = hosts,
            Event::Todos(_)
            | Event::Status(_)
            | Event::Stamp(_)
            | Event::Vault(_)
            | Event::Inbox(_)
            | Event::Clip(_)
            | Event::ShellOutput(_) => {}
        }
    }

    /// The call with this id: the conversation's own, or one its subagents made.
    fn tool(&mut self, id: &str) -> Option<&mut Tool> {
        let calls = self
            .messages
            .iter_mut()
            .rev()
            .filter_map(|m| m.tool.as_mut());
        let mut nested = Vec::new();
        for tool in calls {
            if tool.id == id {
                return Some(tool);
            }
            nested.push(tool);
        }
        nested
            .into_iter()
            .filter_map(|t| t.subagent.as_mut())
            .flat_map(|s| s.steps.iter_mut().rev())
            .filter_map(|m| m.tool.as_mut())
            .find(|t| t.id == id)
    }

    /// Stop the open agent's turn.
    pub fn interrupt(&self) -> Do {
        let busy = self.agent().is_some_and(|a| a.status == Status::Busy);
        match &self.open {
            Some(id) if self.working.is_some() || busy => Do::Interrupt(id.clone()),
            _ => Do::Nothing,
        }
    }

    /// Its turn runs and it isn't asking: the one answer the stop button, Esc and the live
    /// line's "Working" all take (a question takes Esc and the composer's button instead).
    pub fn busy(&self) -> bool {
        let busy = self.agent().is_some_and(|a| a.status == Status::Busy);
        self.ask.is_none() && (self.working.is_some() || busy)
    }

    pub fn select(&mut self, id: AgentId) -> Do {
        if self.open.as_ref() == Some(&id) {
            return Do::Nothing;
        }
        if let Some(left) = self.open.take()
            && (!self.awaiting || !self.messages.is_empty())
        {
            let from = self.messages.len().saturating_sub(SEEN);
            let left_as = Left {
                messages: self.messages.split_off(from),
                queued: std::mem::take(&mut self.queued),
                ask: self.ask.take(),
                working: self.working.take(),
            };
            self.seen.insert(left, left_as);
        }
        self.close();
        self.open = Some(id.clone());
        self.awaiting = true;
        let left = self.seen.get(&id).cloned().unwrap_or_default();
        (self.messages, self.queued) = (left.messages, left.queued);
        // its turn or question only while the list says so: either may have ended since
        match self.agent().map(|a| a.status) {
            Some(Status::Waiting) => (self.ask, self.working) = (left.ask, left.working),
            Some(Status::Busy) => self.working = left.working,
            _ => {}
        }
        self.ask_at = self.ask.as_ref().map_or(0, |a| a.selected);
        Do::Follow(id)
    }

    /// A late disk read must never overwrite a stream, another agent, or a newer memory copy.
    pub(super) fn recall(&mut self, id: &AgentId, messages: Vec<Message>) -> bool {
        if self.open.as_ref() != Some(id)
            || !self.awaiting
            || self.seen.contains_key(id)
            || !self.messages.is_empty()
            || messages.is_empty()
        {
            return false;
        }
        self.messages = messages;
        true
    }

    pub fn agent(&self) -> Option<&Agent> {
        self.list
            .iter()
            .find(|a| self.open.as_ref() == Some(&a.id()))
    }

    /// The ended agent itself listed again (its machine's list came late), to reopen; never a
    /// same-named one: one back under a new pid is the shell's to take back (`Desks::reclaim`).
    pub fn returned(&self) -> Option<AgentId> {
        let id = self.ended.as_ref()?.id();
        self.list.iter().map(Agent::id).find(|a| *a == id)
    }

    /// The agent's last messages: live when open, else as it was left.
    pub fn glimpse(&self, id: &AgentId) -> &[Message] {
        match self.open.as_ref() == Some(id) {
            true => &self.messages,
            false => self.seen.get(id).map_or(&[], |l| l.messages.as_slice()),
        }
    }

    fn close(&mut self) {
        self.open = None;
        self.messages.clear();
        self.pending = None;
        self.landed.clear();
        self.starting = None;
        self.ask = None;
        self.typing = None;
        self.queued.clear();
        self.held.clear();
        self.retry_receipt = None;
        self.confirmed = false;
        self.working = None;
        self.ended = None;
        self.restoring = None;
        self.awaiting = false;
    }
}

#[path = "state_restore.rs"]
mod restore;

#[path = "state_send.rs"]
mod send;

#[path = "state_ask.rs"]
mod ask;

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
