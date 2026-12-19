//! The wire between valerie-server and its apps: every event and route, defined once.

pub mod agents;
pub mod clip;
pub mod connections;
pub mod hosts;
pub mod images;
pub mod launch;
pub mod models;
pub mod past;
pub mod requests;
pub mod routes;
pub mod shell;
pub mod status;
pub mod sync;
pub mod terminal;
pub mod transfer;
pub mod vault;

use serde::{Deserialize, Serialize};

pub use agents::{Agent, AgentId, Host, Message, Role, Status, Tool, ToolKind, ToolState};
pub use agents::{Ask, Change, Choice, Diff, DiffLine, Subagent, Turn, Working};
pub use requests::{Answer, Edit, Hunk, Move, PaneAt, Rename, Send};

/// One server-sent event; each SSE frame is one `data:` line holding one of these as JSON.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Event {
    /// Every live agent, on connect and on each change (`GET /agents`).
    Agents(Vec<Agent>),
    /// The machines in the list and which are up; on a hub, before each `Agents`.
    Hosts(Vec<Host>),
    /// The conversation so far, replacing what was shown (on connect and after /clear).
    Reset(Vec<Message>),
    /// One new message.
    Message(Message),
    /// A tool call's result: the call with this id is done or failed.
    ToolDone {
        id: String,
        state: ToolState,
        output: String,
    },
    /// The question the agent now waits on; `None` once it is answered or gone. Sent on
    /// connect (after `Reset`) while the agent is waiting, and on each change.
    Ask(Option<Ask>),
    /// The prompts typed while the agent was busy, oldest first, replacing the last list; sent
    /// on each change (empty once it took them).
    Queued(Vec<String>),
    /// The turn in progress; `None` when the agent stops working. Sent on connect while busy,
    /// when it becomes busy, and as its token count grows.
    Working(Option<Working>),
    /// A subagent's new message: `parent` is the id of the Task/Agent call that started it.
    Step { parent: String, message: Message },
    /// The subagent started by this Task/Agent call finished.
    SubagentDone { parent: String },
    /// Home.md's lines, on connect and on every change of the file (`GET /todos`).
    Todos(Vec<vault::TodoLine>),
    /// Usage limits, agents' context and finishes, the server's vital signs (`GET /status`).
    Status(status::Report),
    /// The vault's stamp and the app release offered, first on `GET /events`.
    Stamp(sync::Stamp),
    /// Files changed in the vault (`GET /events`).
    Vault(sync::VaultChanged),
    /// What waits for a device, oldest first, on connect and on each change (`GET /inbox`).
    Inbox(Vec<transfer::Transfer>),
    /// Another clip is on the shared clipboard (`GET /clip/stream`).
    Clip(clip::ClipSet),
    /// The last lines of a background shell's output, escapes stripped (`GET SHELL_OUTPUT`).
    ShellOutput(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_route_encodes_the_path() {
        assert_eq!(routes::file("/w/a b#1.png"), "/file?path=/w/a%20b%231.png");
        assert_eq!(routes::file("/w/é"), "/file?path=/w/%C3%A9");
    }

    #[test]
    fn events_round_trip() {
        let agent = Agent {
            host: "hub1".into(),
            pid: 7,
            name: "a".into(),
            cwd: "/x".into(),
            status: Status::Busy,
            last: Vec::new(),
        };
        let said = Message::said(Role::User, "hi\nthere");
        let tool = Tool {
            id: "t1".into(),
            kind: ToolKind::Execute,
            command: "ls".into(),
            state: ToolState::Running,
            ..Tool::default()
        };
        let call = Message {
            role: Role::Tool,
            text: "List files".into(),
            tool: Some(tool),
            ..Message::default()
        };
        let done = Event::ToolDone {
            id: "t1".into(),
            state: ToolState::Failed,
            output: "no".into(),
        };
        let events = [
            Event::Agents(vec![agent]),
            Event::Reset(vec![said.clone(), call.clone()]),
            Event::Message(call),
            done,
            Event::Ask(Some(Ask {
                title: "Bash command".into(),
                detail: vec!["Do you want to proceed?".into()],
                command: "ls".into(),
                choices: vec![Choice {
                    key: "1".into(),
                    label: "Yes".into(),
                    ..Choice::default()
                }],
                selected: 0,
                since_ms: 0,
            })),
            Event::Queued(vec!["later".into()]),
            Event::Working(Some(Working {
                since_ms: 1,
                tokens: 2,
            })),
        ];
        for event in events {
            let json = serde_json::to_string(&event).unwrap();
            assert_eq!(
                serde_json::from_str::<Event>(&json).unwrap(),
                event,
                "{json}"
            );
        }
    }
}
