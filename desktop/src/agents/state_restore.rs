//! A saved agent's identity can supply a preview before its host reports who is running.

use super::{Agent, Agents};

impl Agents {
    /// Only use the saved agent for presentation. Its idle status is a placeholder.
    pub fn preview_agent(&self) -> Option<&Agent> {
        self.agent().or(self.restoring.as_ref())
    }

    fn reported(&self, agent: &Agent) -> bool {
        // A standalone server sends Agents alone, even for an empty list.
        self.listed
            && (self.hosts.is_empty() || self.hosts.iter().any(|h| h.name == agent.host && h.up))
    }

    pub(in crate::agents) fn restore(&mut self, agent: Agent) {
        if self.agent().is_some() || self.open.as_ref() != Some(&agent.id()) {
            return;
        }
        if self.reported(&agent) {
            self.end(Some(agent));
        } else {
            self.restoring = Some(agent);
        }
    }

    pub(super) fn update_list(&mut self, list: Vec<Agent>) {
        let previous = self.agent().cloned();
        self.list = list;
        self.listed = true;
        if self.open.is_none() {
            return;
        }
        if let Some(live) = self.agent() {
            // A recycled pid must not keep a preview from a different project.
            if self.awaiting
                && self
                    .restoring
                    .as_ref()
                    .is_some_and(|a| a.cwd != live.cwd || a.name != live.name)
            {
                self.messages.clear();
            }
            self.restoring = None;
        } else if let Some(saved) = self.restoring.take() {
            self.restore(saved);
        } else {
            self.end(previous);
        }
    }

    fn end(&mut self, agent: Option<Agent>) {
        let messages = std::mem::take(&mut self.messages);
        self.close();
        self.ended = agent;
        self.messages = messages;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::state::{Do, tests::agent};
    use valerie_proto::{Event, Host, Message, Role};

    fn saved() -> Agent {
        Agent {
            host: "workstation".into(),
            name: "dex2".into(),
            ..agent(42)
        }
    }

    fn startup() -> Agents {
        let mut s = Agents::default();
        s.select(saved().id());
        s.restore(saved());
        s
    }

    fn messages(text: &str) -> Vec<Message> {
        vec![Message::said(Role::User, text)]
    }

    #[test]
    fn cached_thread_before_first_list_then_live() {
        let mut s = startup();
        assert!(s.awaiting && s.ended.is_none() && s.agent().is_none());
        assert_eq!(s.preview_agent(), Some(&saved()));
        assert!(matches!(s.submit("wait".into()), Do::Refuse(_)));
        assert!(s.recall(&saved().id(), messages("cached")));
        s.apply(Event::Agents(vec![saved()]));
        assert!(s.ended.is_none() && s.restoring.is_none());
        assert_eq!(s.messages, messages("cached"));
        s.apply(Event::Reset(messages("live")));
        assert!(!s.awaiting);
        assert_eq!(s.messages, messages("live"));
    }

    #[test]
    fn conversation_can_beat_the_list_and_disk() {
        let mut s = startup();
        s.apply(Event::Reset(messages("live")));
        assert!(!s.recall(&saved().id(), messages("late")));
        assert!(s.ended.is_none() && !s.awaiting);
        s.apply(Event::Agents(vec![saved()]));
        assert_eq!(s.messages, messages("live"));
    }

    #[test]
    fn empty_list_confirms_the_end_before_or_after_opening() {
        for early in [false, true] {
            let mut s = Agents::default();
            if early {
                s.apply(Event::Agents(vec![]));
            }
            s.select(saved().id());
            s.restore(saved());
            if !early {
                assert!(s.recall(&saved().id(), messages("cached")));
                s.apply(Event::Agents(vec![]));
                assert_eq!(s.messages, messages("cached"));
            }
            assert!(s.open.is_none() && !s.awaiting);
            assert_eq!(s.ended, Some(saved()));
            s.apply(Event::Agents(vec![saved()]));
            assert_eq!(s.returned(), Some(saved().id()));
        }
    }

    #[test]
    fn another_hosts_list_cannot_end_the_restored_agent() {
        let mut s = startup();
        let hosts = |up| {
            Event::Hosts(vec![Host {
                name: saved().host,
                up,
            }])
        };
        s.apply(hosts(false));
        s.apply(Event::Agents(vec![agent(42)]));
        assert!(s.ended.is_none() && s.awaiting);
        s.apply(hosts(true));
        s.apply(Event::Agents(vec![saved()]));
        assert_eq!(s.agent(), Some(&saved()));
    }

    #[test]
    fn recycled_pid_drops_the_saved_preview() {
        let mut s = startup();
        assert!(s.recall(&saved().id(), messages("cached")));
        s.apply(Event::Agents(vec![Agent {
            cwd: "/other".into(),
            ..saved()
        }]));
        assert!(s.messages.is_empty());
    }
}
