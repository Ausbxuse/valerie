//! The conversation's keys that leave it: `Space f a` the agents picker; `:` and the user's leader maps it doesn't have (iter-864 `agent_leader`): the window's editor column takes the keyboard and nvim the keys; with no editor here, `:` opens the command palette (iter-864's agentcolon) and the app's own leader maps (`Space f f`, `Space f g`, `Space e`…) open what nvim's would.

use gpui::{Context, Entity, Window};

use super::view::Shell;
use crate::agents::view::AgentsView;
use crate::agents::view_keys::{PickAgents, ToNvim};
use crate::picker::view::Mode;

impl Shell {
    pub(super) fn pick_agents(
        &mut self,
        _: &Entity<AgentsView>,
        _: &PickAgents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_picker(Mode::Agents, window, cx);
    }

    pub(super) fn agent_to_nvim(
        &mut self,
        _: &Entity<AgentsView>,
        ev: &ToNvim,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((id, editor)) = self.editor.clone() else {
            match without_editor(&ev.0) {
                Some(Here::Pick(mode)) => self.open_picker(mode, window, cx),
                Some(Here::Files) => self.open_files(window, cx),
                None => {}
            }
            return;
        };
        self.strip.focus(id);
        self.settle(window, cx);
        editor.read(cx).send(&ev.0);
    }
}

/// What a key sequence does with no editor column: what the app's nvim maps (editor/leader.lua)
/// would have opened, as iter-864's always-running nvim gave it.
#[derive(Debug, PartialEq)]
enum Here {
    Pick(Mode),
    Files,
}

fn without_editor(keys: &str) -> Option<Here> {
    Some(match keys {
        ":" => Here::Pick(Mode::Palette),
        "<Space>ff" => Here::Pick(Mode::Files),
        "<Space>fr" => Here::Pick(Mode::Recent),
        "<Space>gg" => Here::Pick(Mode::scope("changes")),
        "<Space>gc" => Here::Pick(Mode::scope("commits")),
        "<Space>gB" => Here::Pick(Mode::scope("branches")),
        "<Space>gz" => Here::Pick(Mode::scope("stashes")),
        "<Space>fg" => Here::Pick(Mode::Grep),
        "<Space>e" | "<Space>N" | "<Space>n" => Here::Files,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Here, Mode, without_editor};

    #[test]
    fn leader_maps_without_an_editor() {
        assert_eq!(without_editor(":"), Some(Here::Pick(Mode::Palette)));
        assert_eq!(without_editor("<Space>ff"), Some(Here::Pick(Mode::Files)));
        assert_eq!(without_editor("<Space>fg"), Some(Here::Pick(Mode::Grep)));
        assert_eq!(without_editor("<Space>e"), Some(Here::Files));
        assert_eq!(without_editor("<Space>x"), None);
    }
}
