//! The model menu's talk with the agent's server: opened on the models as last read, read again
//! behind, the pick posted; its keys.

use gpui::{AppContext as _, Context};
use valerie_proto::models::{ModelSettings, pill_label};
use valerie_proto::{AgentId, routes};

use super::Menu;
use crate::agents::composer_view::ComposerView;
use crate::client;
use crate::warm::{self, Hold, Kept};

/// Each agent's models as last read. Reading them walks the agent's own picker (seconds), so the
/// menu opens with these and the read goes on behind it.
static KEPT: Kept<AgentId, ModelSettings> = Kept::empty();

impl ComposerView {
    /// The pill's tooltip: the model and effort once read, else the model the transcript names
    /// ("Model" before it names one).
    pub(in crate::agents) fn pill_words(&self) -> Option<String> {
        match &self.models.known {
            Some(s) => {
                let label = s.current().map_or(s.model.as_str(), |m| m.label.as_str());
                Some(pill_label(label, s.effort.as_deref()))
            }
            None => self
                .model
                .clone()
                .or_else(|| self.models.agent.as_ref().map(|_| "Model".into())),
        }
    }

    pub fn set_model_agent(&mut self, agent: Option<AgentId>) {
        if self.models.agent != agent {
            self.models.known = agent.as_ref().and_then(|id| KEPT.get(id));
            self.models.agent = agent;
            self.models.menu = Menu::Closed;
        }
    }

    /// Another agent's models, for an agent not read yet: those of the family its transcript
    /// names, with nothing ticked (a Codex agent's model is in none).
    fn like_others(&self) -> Option<Menu> {
        let family = self.model.as_deref()?.split(' ').next()?.to_owned();
        let of = |s: &ModelSettings| s.models.iter().position(|m| m.label.contains(&family));
        let mut settings = KEPT.newest(|s| of(s).is_some())?;
        let sel = of(&settings)?;
        (settings.model, settings.effort) = (String::new(), None);
        Some(Menu::Ready {
            effort: settings.models[sel].default_effort.clone(),
            settings,
            sel,
            busy: false,
        })
    }

    /// Opens the menu (closes it when open) as last read, asking the agent's server again.
    pub(in crate::agents) fn toggle_models(&mut self, cx: &mut Context<Self>) {
        if self.models.menu.is_open() {
            self.models.menu = Menu::Closed;
            return cx.notify();
        }
        let Some(id) = self.models.agent.clone() else {
            return;
        };
        let known = self.models.known.clone().map(Menu::on);
        let menu = known.or_else(|| self.like_others());
        let m = &mut self.models;
        m.menu = menu.unwrap_or(Menu::Loading);
        (m.touched, m.enter, m.hold) = (false, false, Some(Hold::new(cx)));
        cx.notify();
        if m.asking.as_ref() == Some(&id) {
            return; // closed and opened again: that read's answer is on its way
        }
        m.asking = Some(id.clone());
        let path = id.route(&routes::model(id.pid));
        let read = move || settings(client::get(&path));
        warm::open(&KEPT, id.clone(), read, cx, move |v: &mut Self, got, cx| {
            v.models_read(id, got, cx)
        });
    }

    /// The agent's picker was read: its settings fill the menu.
    fn models_read(
        &mut self,
        id: AgentId,
        got: Result<ModelSettings, String>,
        cx: &mut Context<Self>,
    ) {
        let m = &mut self.models;
        if m.asking.as_ref() == Some(&id) {
            m.asking = None;
        }
        if m.agent.as_ref() != Some(&id) {
            return;
        }
        if let Ok(s) = &got {
            m.known = Some(s.clone());
        }
        if !m.menu.is_open() {
            return;
        }
        m.menu = match got {
            Ok(s) => m.menu.read_again(s, m.touched),
            Err(why) => Menu::Failed(why),
        };
        if std::mem::take(&mut m.enter) {
            self.apply_model(cx);
        }
    }

    /// Enter: the highlighted model and effort, for this session (once the agent's picker,
    /// still being read, is free).
    pub(in crate::agents) fn apply_model(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let reading = self.models.asking.is_some() && self.models.asking == self.models.agent;
        if let (true, Menu::Ready { busy, .. }) = (reading, &mut self.models.menu) {
            (*busy, self.models.enter) = (true, true);
            return;
        }
        let (Some(change), Some(id)) = (self.models.menu.change(), self.models.agent.clone())
        else {
            if !matches!(self.models.menu, Menu::Failed(_)) {
                self.models.menu = Menu::Closed;
            }
            return;
        };
        if let Menu::Ready { busy, .. } = &mut self.models.menu {
            *busy = true;
        }
        let path = id.route(&routes::model(id.pid));
        let body = serde_json::to_value(&change).unwrap_or_default();
        cx.spawn(async move |this, cx| {
            let post = cx.background_spawn(async move { settings(client::post(&path, body)) });
            let got = post.await;
            let _ = this.update(cx, |v, cx| v.model_set(id, got, cx));
        })
        .detach();
    }

    /// The agent switched (the menu closes) or said why not.
    fn model_set(
        &mut self,
        id: AgentId,
        got: Result<ModelSettings, String>,
        cx: &mut Context<Self>,
    ) {
        if let Ok(s) = &got {
            KEPT.put(id.clone(), s.clone());
        }
        let m = &mut self.models;
        if m.agent.as_ref() != Some(&id) {
            return;
        }
        let menu = match got {
            Ok(s) => {
                m.known = Some(s);
                Menu::Closed
            }
            Err(why) => Menu::Failed(format!("model not changed: {why}")),
        };
        if m.menu.is_open() {
            m.menu = menu;
        }
        cx.notify();
    }

    /// The menu's keys while it is open (Esc closes); true when taken.
    pub(in crate::agents) fn model_key(
        &mut self,
        key: &str,
        ctrl: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.models.menu.is_open() {
            return false;
        }
        self.models.touched |= !matches!(key, "enter" | "escape");
        let m = &mut self.models.menu;
        match (ctrl, key) {
            (false, "escape") | (true, "c" | "[") => *m = Menu::Closed,
            (false, "enter") if matches!(m, Menu::Failed(_)) => *m = Menu::Closed,
            (false, "down" | "j") | (true, "n") => m.move_model(1),
            (false, "up" | "k") | (true, "p") => m.move_model(-1),
            (false, "right" | "l") => m.move_effort(1),
            (false, "left" | "h") => m.move_effort(-1),
            (false, "enter") => self.apply_model(cx),
            _ => {}
        }
        cx.notify();
        true
    }
}

fn settings(answer: Result<String, String>) -> Result<ModelSettings, String> {
    serde_json::from_str(&answer?).map_err(|e| e.to_string())
}
