//! What the inbox knows (no gpui): every agent that waits for you, its question and what it said
//! before asking, which one is lit, and what was answered here; keys in, requests out.

use valerie_proto::{Agent, AgentId, Ask, Message, Role, Status};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub agent: Agent,
    pub ask: Option<Ask>,
    /// The question is as read before the inbox opened: shown, not answered until it is read again.
    pub early: bool,
    /// Its own last question: the last line ending in `?` of its newest reply.
    pub said: Option<String>,
    /// The choice answered here, until it asks again.
    pub answered: Option<String>,
}

impl Row {
    /// Still waits for an answer from here.
    pub fn open(&self) -> bool {
        self.agent.status == Status::Waiting && self.answered.is_none()
    }
}

/// What a key or an event asks the view to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    None,
    /// Type this choice's key into that agent.
    Answer(AgentId, String),
    /// Open that agent.
    Go(AgentId),
    Close,
}

#[derive(Debug, Default)]
pub struct Inbox {
    /// Agents in the order they came to wait; one stays (folded) once it moved on.
    pub rows: Vec<Row>,
    pub sel: usize,
}

impl Inbox {
    /// A new agent list: those that came to wait join the end, gone ones leave, the rest
    /// take their new state (asking again opens a folded row).
    pub fn agents(&mut self, list: &[Agent]) {
        self.rows
            .retain(|r| list.iter().any(|a| a.id() == r.agent.id()));
        for a in list {
            match self.rows.iter_mut().find(|r| r.agent.id() == a.id()) {
                Some(r) => {
                    let asks_again = a.status == Status::Waiting && r.agent.status != a.status;
                    if asks_again {
                        r.answered = None;
                    }
                    if a.status != Status::Waiting {
                        r.ask = None;
                    }
                    r.agent = a.clone();
                }
                None if a.status == Status::Waiting => self.rows.push(Row {
                    agent: a.clone(),
                    ask: None,
                    early: false,
                    said: last_question(&a.last),
                    answered: None,
                }),
                None => {}
            }
        }
        self.sel = self.sel.min(self.rows.len().saturating_sub(1));
    }

    /// The agents whose conversation the inbox follows: those that wait.
    pub fn followed(&self) -> Vec<AgentId> {
        let waiting = self
            .rows
            .iter()
            .filter(|r| r.agent.status == Status::Waiting);
        waiting.map(|r| r.agent.id()).collect()
    }

    pub fn ask(&mut self, id: &AgentId, ask: Option<Ask>) {
        if let Some(r) = self.row(id) {
            if ask.is_some() && r.ask != ask {
                r.answered = None; // a new question
            }
            (r.early, r.ask) = (false, ask);
        }
    }

    /// The question as it was read before, until `ask` says it.
    pub fn remember(&mut self, id: &AgentId, ask: Option<Ask>) {
        if let Some(r) = self.row(id).filter(|r| r.ask.is_none()) {
            (r.early, r.ask) = (ask.is_some(), ask);
        }
    }

    /// The conversation so far (`Reset`) or one more message: keeps its last question.
    pub fn said(&mut self, id: &AgentId, messages: &[Message]) {
        let spoke = messages.iter().any(|m| m.role == Role::Assistant);
        if let (Some(r), true) = (self.row(id), spoke) {
            r.said = last_question(messages);
        }
    }

    /// The answer didn't go through: the row asks again.
    pub fn failed(&mut self, id: &AgentId) {
        if let Some(r) = self.row(id) {
            r.answered = None;
        }
    }

    /// Every agent that waits has its question on its row.
    pub fn asked(&self) -> bool {
        self.rows.iter().all(|r| !r.open() || r.ask.is_some())
    }

    pub fn open_count(&self) -> usize {
        self.rows.iter().filter(|r| r.open()).count()
    }

    /// `key` is gpui's key name ("enter", "j", "3").
    pub fn key(&mut self, key: &str) -> Do {
        let n = self.rows.len();
        match key {
            "j" | "down" if n > 0 => self.sel = (self.sel + 1).min(n - 1),
            "k" | "up" => self.sel = self.sel.saturating_sub(1),
            "escape" | "q" => return Do::Close,
            "enter" => {
                return self
                    .rows
                    .get(self.sel)
                    .map_or(Do::None, |r| Do::Go(r.agent.id()));
            }
            k if k.len() == 1 && matches!(k.as_bytes()[0], b'1'..=b'9') => return self.choose(k),
            _ => {}
        }
        Do::None
    }

    /// Answers the lit agent with the choice of `key`; the next one still asking lights up.
    pub fn choose(&mut self, key: &str) -> Do {
        let Some(r) = self.rows.get_mut(self.sel).filter(|r| r.open() && !r.early) else {
            return Do::None;
        };
        let choices = r
            .ask
            .as_ref()
            .map(|a| a.choices.as_slice())
            .unwrap_or_default();
        let Some(choice) = choices.iter().find(|c| c.key == key) else {
            return Do::None;
        };
        r.answered = Some(choice.label.clone());
        let id = r.agent.id();
        let n = self.rows.len();
        let next = (1..n)
            .map(|k| (self.sel + k) % n)
            .find(|&i| self.rows[i].open());
        self.sel = next.unwrap_or(self.sel);
        Do::Answer(id, key.to_owned())
    }

    /// Lights the row of `id` (a click).
    pub fn select(&mut self, id: &AgentId) {
        if let Some(at) = self.rows.iter().position(|r| r.agent.id() == *id) {
            self.sel = at;
        }
    }

    fn row(&mut self, id: &AgentId) -> Option<&mut Row> {
        self.rows.iter_mut().find(|r| r.agent.id() == *id)
    }
}

/// The question its newest reply ends on.
fn last_question(messages: &[Message]) -> Option<String> {
    let last = messages.iter().rev().find(|m| m.role == Role::Assistant)?;
    question(&last.text)
}

/// The last line ending in `?`, its last sentence, without Markdown emphasis.
pub fn question(text: &str) -> Option<String> {
    let line = text
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.ends_with('?'))?;
    let sentence = line.rsplit_terminator(['.', '!']).next().unwrap_or(line);
    Some(sentence.trim().replace("**", "").replace('`', ""))
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
