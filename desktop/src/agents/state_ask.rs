//! The open agent's question: the marked choice moving, an answer chosen, the question gone once
//! answered (state.rs).

use super::{Agents, Do};

impl Agents {
    /// The answer landed: the question is gone, so the keys scroll and stop again (the stream
    /// only says so once the agent's status moves on).
    pub fn answered(&mut self) {
        self.ask = None;
        self.ask_at = 0;
    }

    /// Moves the asked choice Enter would take, staying within the choices.
    pub fn ask_move(&mut self, by: i32) {
        if let Some(ask) = &self.ask {
            let last = ask.choices.len().saturating_sub(1) as i32;
            self.ask_at = (self.ask_at as i32 + by).clamp(0, last) as usize;
        }
    }

    /// Answers with the choice whose key is `key`, or with the marked one when `None`.
    pub fn answer(&self, key: Option<&str>) -> Do {
        let (Some(id), Some(ask)) = (&self.open, &self.ask) else {
            return Do::Nothing;
        };
        let choice = match key {
            Some(key) => ask.choices.iter().find(|c| c.key == key),
            None => ask.choices.get(self.ask_at),
        };
        match choice {
            Some(c) if c.typed => Do::Type(c.key.clone()),
            Some(c) => Do::Answer(id.clone(), c.key.clone()),
            None => Do::Nothing,
        }
    }
}
