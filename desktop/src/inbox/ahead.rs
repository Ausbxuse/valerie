//! Each waiting agent's question, read once as it comes to wait, so the inbox opens with them all.

use std::collections::HashMap;

use gpui::{Context, Task};
use valerie_proto::{Agent, AgentId, Ask, Event, Status, routes};

use crate::client;
use crate::warm::Kept;

/// The question each agent asked last, as far as it was read.
pub static ASKS: Kept<AgentId, Ask> = Kept::empty();

/// One reading per agent that waits; none open once its question came.
pub struct Ahead(HashMap<AgentId, Option<Task<()>>>);

impl Ahead {
    pub fn new() -> Self {
        Ahead(HashMap::new())
    }

    /// The agents as listed now; `mine` finds this in the view that has it.
    pub fn follow<V: 'static>(
        &mut self,
        list: &[Agent],
        cx: &mut Context<V>,
        mine: fn(&mut V) -> &mut Ahead,
    ) {
        let waiting = |a: &&Agent| a.status == Status::Waiting;
        let ids: Vec<AgentId> = list.iter().filter(waiting).map(Agent::id).collect();
        self.0.retain(|id, _| ids.contains(id));
        for id in ids {
            self.0.entry(id.clone()).or_insert_with(|| {
                let path = id.route(&routes::stream(id.pid));
                Some(client::stream(path, cx, move |v, event, _| {
                    if let Event::Ask(Some(ask)) = event {
                        ASKS.put(id.clone(), ask);
                        mine(v).0.insert(id.clone(), None);
                    }
                }))
            });
        }
    }
}
