//! A window whose agent ended taken off the rail while another is shown (shell/reclaim.rs).

use valerie_proto::AgentId;

use super::Desks;

impl<T> Desks<T> {
    /// Removes a desk that isn't shown (its agent ended), its parked columns out; the shown one
    /// stays where it is. `false` for the shown desk or one not here.
    pub fn remove_hidden(&mut self, agent: &AgentId) -> bool {
        let Some(i) = self
            .list
            .iter()
            .position(|d| d.agent.as_ref() == Some(agent))
        else {
            return false;
        };
        if i == self.at || self.list.len() < 2 {
            return false;
        }
        let gone = self.list.remove(i).id;
        self.recent.retain(|id| *id != gone);
        if i < self.at {
            self.at -= 1;
        }
        true
    }
}
