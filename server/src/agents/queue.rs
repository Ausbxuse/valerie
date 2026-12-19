//! The prompts waiting while the agent is busy, kept from the transcript's queue-operation
//! lines: enqueue adds one, dequeue takes the oldest, remove takes one by its text, popAll
//! takes them all back into the input box.

use serde_json::Value;

#[derive(Default)]
pub struct Queue {
    /// Everything queued, oldest first, including Claude Code's own notices (`<task-…>`).
    all: Vec<String>,
}

impl Queue {
    /// What the user sees queued: their own prompts, not Claude Code's notices.
    pub fn shown(&self) -> Vec<String> {
        self.all
            .iter()
            .map(|t| super::transcript::unwrap_pasted(t))
            .filter(|t| !super::transcript::tagged(t))
            .map(|t| t.into_owned())
            .collect()
    }

    /// Applies a queue-operation line; the shown queue when it changed.
    pub fn apply(&mut self, line: &Value) -> Option<Vec<String>> {
        let before = self.shown();
        let content = line["content"].as_str().unwrap_or("");
        match line["operation"].as_str()? {
            "enqueue" => self.all.push(content.to_owned()),
            "dequeue" if !self.all.is_empty() => drop(self.all.remove(0)),
            "remove" => {
                let at = self.all.iter().position(|t| t == content);
                at.map(|i| self.all.remove(i));
            }
            "popAll" => self.all.clear(),
            _ => {}
        }
        let now = self.shown();
        (now != before).then_some(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn operations_change_the_queue() {
        let mut queue = Queue::default();
        let op = |op: &str, content: &str| json!({"operation": op, "content": content});
        let check: [(Value, Option<&[&str]>); 7] = [
            (op("enqueue", "a"), Some(&["a"])),
            (op("enqueue", "<task-notification>x"), None),
            (op("enqueue", "b"), Some(&["a", "b"])),
            (json!({"operation": "dequeue"}), Some(&["b"])),
            (json!({"operation": "dequeue"}), None),
            (op("remove", "b"), Some(&[])),
            (op("popAll", "c"), None),
        ];
        for (line, want) in check {
            let want = want.map(|w| w.iter().map(|t| t.to_string()).collect::<Vec<_>>());
            assert_eq!(queue.apply(&line), want, "{line}");
        }
    }
}
