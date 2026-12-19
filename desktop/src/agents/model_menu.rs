//! The model + effort pill's menu (iter-864 `attach_model`): the agent's models from its own
//! `/model` picker (asked of its server), j/k pick a model, h/l its effort, Enter switches them
//! for this session.

use valerie_proto::AgentId;
use valerie_proto::models::{ModelChange, ModelSettings};

use crate::warm::Hold;

mod ask;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Menu {
    #[default]
    Closed,
    Loading,
    Failed(String),
    Ready {
        settings: ModelSettings,
        sel: usize,
        effort: Option<String>,
        busy: bool,
    },
}

/// The open agent, its menu, and the settings last read from it (the pill's words).
#[derive(Default)]
pub struct ModelMenu {
    pub agent: Option<AgentId>,
    pub menu: Menu,
    known: Option<ModelSettings>,
    /// The agent whose picker is being read.
    asking: Option<AgentId>,
    /// A model or an effort was picked out since the menu opened: a fresh read keeps it.
    touched: bool,
    /// Enter came before the fresh read: it is done on it.
    enter: bool,
    pub(super) hold: Option<Hold>,
}

impl Menu {
    /// The menu on the settings' own model and effort.
    fn on(settings: ModelSettings) -> Menu {
        let used = settings.models.iter().position(|m| m.id == settings.model);
        Menu::Ready {
            sel: used.unwrap_or(0),
            effort: settings.effort.clone(),
            settings,
            busy: false,
        }
    }

    /// The menu on settings read again; `keep`: on the model and effort it was on, if still
    /// listed.
    fn read_again(&self, fresh: ModelSettings, keep: bool) -> Menu {
        let mut menu = Menu::on(fresh);
        let Menu::Ready {
            settings: was,
            sel: at,
            effort: level,
            ..
        } = self
        else {
            return menu;
        };
        if let Menu::Ready {
            settings,
            sel,
            effort,
            ..
        } = &mut menu
            && keep
            && let Some(m) = was.models.get(*at)
            && let Some(i) = settings.models.iter().position(|n| n.id == m.id)
        {
            (*sel, *effort) = (i, level.clone());
        }
        menu
    }

    pub fn is_open(&self) -> bool {
        *self != Menu::Closed
    }

    /// Another model `d` rows away (wrapping); its effort kept when it has it, else its default.
    pub fn move_model(&mut self, d: isize) {
        if let Menu::Ready {
            settings,
            sel,
            effort,
            busy: false,
        } = self
        {
            let n = settings.models.len() as isize;
            if n == 0 {
                return;
            }
            *sel = (*sel as isize + d).rem_euclid(n) as usize;
            let m = &settings.models[*sel];
            if !effort.as_ref().is_some_and(|e| m.efforts.contains(e)) {
                *effort = m
                    .default_effort
                    .clone()
                    .or_else(|| m.efforts.first().cloned());
            }
        }
    }

    /// The effort `d` steps along the selected model's slider (stopping at its ends).
    pub fn move_effort(&mut self, d: isize) {
        if let Menu::Ready {
            settings,
            sel,
            effort,
            busy: false,
        } = self
        {
            let Some(m) = settings.models.get(*sel).filter(|m| !m.efforts.is_empty()) else {
                return;
            };
            let at = effort
                .as_ref()
                .and_then(|e| m.efforts.iter().position(|x| x == e));
            let to = (at.unwrap_or(0) as isize + d).clamp(0, m.efforts.len() as isize - 1);
            *effort = Some(m.efforts[to as usize].clone());
        }
    }

    /// What Enter asks for: `None` when it is what the agent has already.
    pub fn change(&self) -> Option<ModelChange> {
        let Menu::Ready {
            settings,
            sel,
            effort,
            busy: false,
        } = self
        else {
            return None;
        };
        let m = settings.models.get(*sel)?;
        let same = settings.model == m.id && settings.effort == *effort;
        (!same).then(|| ModelChange {
            model: m.id.clone(),
            effort: effort.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::models::ModelChoice;

    fn settings(model: &str, effort: &str) -> ModelSettings {
        let choice = |id: &str| ModelChoice {
            id: id.into(),
            label: id.into(),
            efforts: vec!["low".into(), "high".into()],
            ..ModelChoice::default()
        };
        ModelSettings {
            model: model.into(),
            effort: Some(effort.into()),
            models: vec![choice("Opus"), choice("Haiku")],
        }
    }

    fn on(m: &Menu) -> (usize, Option<&str>) {
        match m {
            Menu::Ready { sel, effort, .. } => (*sel, effort.as_deref()),
            _ => (usize::MAX, None),
        }
    }

    #[test]
    fn a_fresh_read_moves_the_menu_unless_it_was_touched() {
        let mut menu = Menu::on(settings("Opus", "low"));
        assert_eq!(on(&menu), (0, Some("low")));
        let fresh = settings("Opus", "high");
        assert_eq!(
            on(&menu.read_again(fresh.clone(), false)),
            (0, Some("high"))
        );
        menu.move_model(1);
        assert_eq!(on(&menu.read_again(fresh.clone(), true)), (1, Some("low")));
        assert_eq!(
            on(&Menu::Loading.read_again(fresh, true)),
            (0, Some("high"))
        );
    }
}
