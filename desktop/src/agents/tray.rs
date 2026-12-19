//! The composer tray's contents as state: the agent's plan (its last TodoWrite), the files
//! edited since the user's last prompt with their changes, the queue, and the model's name.

use valerie_proto::agents::{PlanItem, PlanState};
use valerie_proto::{Change, Diff, DiffLine, Message, Role, ToolKind};

/// A file edited since the last prompt: its path as shown and every edit's change, in order
/// (gaps between them), counted over all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub path: String,
    pub diff: Diff,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tray {
    pub plan: Vec<PlanItem>,
    pub edits: Vec<Edit>,
    pub queue: Vec<String>,
    /// The agent isn't working: nothing in the plan is current.
    pub stopped: bool,
}

impl Tray {
    pub fn of(messages: &[Message], queue: &[String], working: bool, cwd: &str) -> Tray {
        let plan = messages
            .iter()
            .rev()
            .filter_map(|m| m.tool.as_ref())
            .find(|t| !t.plan.is_empty())
            .map(|t| t.plan.clone())
            .unwrap_or_default();
        let since = messages
            .iter()
            .rposition(|m| m.role == Role::User)
            .map_or(0, |i| i + 1);
        let mut edits: Vec<Edit> = Vec::new();
        for m in &messages[since..] {
            let Some(tool) = m.tool.as_ref().filter(|t| t.kind == ToolKind::Edit) else {
                continue;
            };
            let Some(diff) = &tool.diff else { continue };
            let path = short_path(&m.text, cwd);
            match edits.iter_mut().find(|e| e.path == path) {
                Some(e) => {
                    let gap = DiffLine {
                        change: Change::Gap,
                        text: String::new(),
                    };
                    e.diff.added += diff.added;
                    e.diff.removed += diff.removed;
                    e.diff.lines.push(gap);
                    e.diff.lines.extend(diff.lines.iter().cloned());
                }
                None => edits.push(Edit {
                    path,
                    diff: diff.clone(),
                }),
            }
        }
        Tray {
            plan,
            edits,
            queue: queue.to_vec(),
            stopped: !working,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.plan.is_empty() && self.edits.is_empty() && self.queue.is_empty()
    }

    /// "Current: <in progress> · N left" (or "Plan 3/7" once stopped, "All done").
    pub fn plan_line(&self) -> Option<String> {
        let n = self.plan.len();
        let left = self
            .plan
            .iter()
            .filter(|i| i.state != PlanState::Done)
            .count();
        let cur = self
            .plan
            .iter()
            .find(|i| i.state == PlanState::Active)
            .or_else(|| self.plan.iter().find(|i| i.state == PlanState::Pending));
        Some(match cur {
            _ if n == 0 => return None,
            _ if left == 0 => "All done".into(),
            _ if self.stopped => format!("Plan {}/{n}", n - left),
            Some(i) => format!("Current: {} · {left} left", i.text),
            None => format!("{}/{n}", n - left),
        })
    }

    /// "1 file", "3 files", with the lines added and removed over all of them.
    pub fn edit_totals(&self) -> (String, u32, u32) {
        let n = self.edits.len();
        let (a, d) = self
            .edits
            .iter()
            .fold((0, 0), |(a, d), e| (a + e.diff.added, d + e.diff.removed));
        let s = if n == 1 { "" } else { "s" };
        (format!("{n} file{s}"), a, d)
    }
}

/// The model behind the newest assistant message, as people say it ("Opus 4.7").
pub fn model_words(messages: &[Message]) -> Option<String> {
    let id = messages.iter().rev().find(|m| !m.model.is_empty())?;
    let parts: Vec<&str> = id.model.trim_start_matches("claude-").split('-').collect();
    let (name, rest) = parts.split_first()?;
    let version: Vec<&str> = rest
        .iter()
        .take_while(|p| p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()))
        .copied()
        .collect();
    let mut chars = name.chars();
    let first = chars.next()?.to_uppercase();
    let words = format!("{first}{} {}", chars.as_str(), version.join("."));
    Some(words.trim_end().to_owned())
}

/// A path inside the agent's folder, without the folder.
pub fn short_path(path: &str, cwd: &str) -> String {
    let rest = path.strip_prefix(cwd).and_then(|r| r.strip_prefix('/'));
    rest.unwrap_or(path).to_owned()
}

#[cfg(test)]
#[path = "tray_tests.rs"]
mod tests;
