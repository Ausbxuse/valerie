//! A conversation's subagents. Claude Code writes each one's transcript to
//! `<session>/subagents/agent-<id>.jsonl`, beside `agent-<id>.meta.json`, which names the
//! Task/Agent call that started it (`toolUseId`) and gains `"finished": true` at its end.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use valerie_proto::agents::SUBAGENT_STEPS;
use valerie_proto::{Event, Message, Role};

use super::follow::read_from;
use super::transcript::{conversation, Entry, Tail};

pub struct Subagents {
    pub dir: PathBuf,
    /// Each subagent's transcript, by its path.
    followed: HashMap<PathBuf, Followed>,
}

struct Followed {
    /// The id of the call that started it.
    parent: String,
    tail: Tail,
    finished: bool,
}

#[derive(Deserialize)]
struct Meta {
    #[serde(rename = "toolUseId")]
    tool_use_id: String,
    #[serde(default)]
    finished: bool,
}

/// How much of the end of a subagent's log a reset reads: its last steps. The whole logs of a long
/// conversation's subagents are hundreds of MB.
const END: u64 = 256 << 10;

/// One subagent's news: its call's id, its new entries, and whether it finished just now.
type News = (String, Vec<Entry>, bool);

impl Subagents {
    /// The subagents of the conversation in this transcript.
    pub fn new(transcript: &Path) -> Subagents {
        Subagents {
            dir: transcript.with_extension("").join("subagents"),
            followed: HashMap::new(),
        }
    }

    /// What the subagents did since the last read.
    pub fn read(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        for (parent, entries, finished) in self.scan(None) {
            for entry in entries {
                match entry {
                    Entry::Said(message) if shown(&message) => events.push(Event::Step {
                        parent: parent.clone(),
                        message,
                    }),
                    Entry::Result(id, state, output) => {
                        events.push(Event::ToolDone { id, state, output })
                    }
                    _ => {}
                }
            }
            if finished {
                events.push(Event::SubagentDone { parent });
            }
        }
        events
    }

    /// Gives a reset's subagent calls what they did so far, and whether they still work.
    pub fn fill(&mut self, messages: &mut [Message]) {
        let mut done: HashMap<String, Vec<Entry>> = HashMap::new();
        let tools = messages.iter().filter_map(|m| m.tool.as_ref());
        let calls = tools.map(|t| t.id.clone()).collect();
        for (parent, entries, _) in self.scan(Some(&calls)) {
            done.entry(parent).or_default().extend(entries);
        }
        for tool in messages.iter_mut().filter_map(|m| m.tool.as_mut()) {
            let Some(subagent) = &mut tool.subagent else {
                continue;
            };
            let followed = self.followed.values().find(|f| f.parent == tool.id);
            if let Some(followed) = followed {
                subagent.running = !followed.finished;
            }
            let steps: Vec<Message> = conversation(done.remove(&tool.id).unwrap_or_default())
                .into_iter()
                .filter(shown)
                .collect();
            subagent.steps = steps[steps.len().saturating_sub(SUBAGENT_STEPS)..].to_vec();
        }
    }

    /// The subagents' news. With `calls` (a reset's), a log met first is read from near its end
    /// when one of them started it, else only from here on.
    fn scan(&mut self, calls: Option<&HashSet<String>>) -> Vec<News> {
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut news = Vec::new();
        for file in files.flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".meta.json") else {
                continue;
            };
            let Some(meta) = std::fs::read(file.path())
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Meta>(&bytes).ok())
            else {
                continue;
            };
            let log = self.dir.join(format!("{stem}.jsonl"));
            let followed = self.followed.entry(log.clone()).or_insert_with(|| {
                let mut tail = Tail::default();
                if let Some(calls) = calls {
                    let len = std::fs::metadata(&log).map_or(0, |m| m.len());
                    let end = if calls.contains(&meta.tool_use_id) {
                        END
                    } else {
                        0
                    };
                    tail.offset = len.saturating_sub(end);
                }
                Followed {
                    parent: meta.tool_use_id,
                    tail,
                    finished: false,
                }
            });
            let entries = followed.tail.feed(&read_from(&log, followed.tail.offset));
            let finished_now = meta.finished && !followed.finished;
            followed.finished = meta.finished;
            news.push((followed.parent.clone(), entries, finished_now));
        }
        news
    }
}

/// A subagent's own messages and calls; the prompt it was given is its call's job, not a step.
fn shown(message: &Message) -> bool {
    message.role != Role::User
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::tools;
    use serde_json::json;

    #[test]
    fn subagents_fill_their_calls_and_report_their_end() {
        let dir = std::env::temp_dir().join(format!("valerie-sub-{}", std::process::id()));
        let subs = dir.join("s1/subagents");
        std::fs::create_dir_all(&subs).unwrap();
        let meta = |finished: bool| {
            json!({"toolUseId":"t1","agentType":"Explore","finished":finished}).to_string()
        };
        std::fs::write(subs.join("agent-a.meta.json"), meta(false)).unwrap();
        let lines = [
            json!({"type":"user","isSidechain":true,"message":{"content":"look around"}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"found it"}]}}),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(subs.join("agent-a.jsonl"), text).unwrap();

        let call = json!({"type":"tool_use","id":"t1","name":"Agent",
            "input":{"description":"Explore","subagent_type":"Explore"}});
        let mut messages = vec![tools::call(&call)];
        let mut subagents = Subagents::new(&dir.join("s1.jsonl"));
        subagents.fill(&mut messages);
        let filled = messages[0]
            .tool
            .as_ref()
            .unwrap()
            .subagent
            .as_ref()
            .unwrap();
        assert_eq!(filled.kind, "Explore");
        assert!(filled.running);
        assert_eq!(filled.steps, [Message::said(Role::Assistant, "found it")]);

        std::fs::write(subs.join("agent-a.meta.json"), meta(true)).unwrap();
        let done = Event::SubagentDone {
            parent: "t1".into(),
        };
        assert_eq!(subagents.read(), [done]);
        assert_eq!(subagents.read(), []);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
