//! A past session's row, folded from its transcript's entries one at a time (so a transcript
//! that grows is read on, never again): folder, title, first prompt, how many messages, and
//! whether it was a headless run.

use std::path::Path;

use serde_json::Value;
use valerie_proto::past::Past;

use crate::agents::transcript::unspoken;

const PROMPT_MAX: usize = 400;

/// What a transcript's entries said of it so far.
#[derive(Default)]
pub struct Head {
    cwd: String,
    prompt: String,
    messages: u32,
    titles: Titles,
    /// An entry named an `sdk-…` entrypoint / another one.
    headless: bool,
    typed: bool,
}

impl Head {
    /// Takes in one entry.
    pub fn see(&mut self, v: &Value) {
        let kind = v["type"].as_str().unwrap_or_default();
        if self.cwd.is_empty() {
            self.cwd = str_of(&v["cwd"]);
        }
        if let Some(entry) = v["entrypoint"].as_str() {
            match entry.starts_with("sdk") {
                true => self.headless = true,
                false => self.typed = true,
            }
        }
        match kind {
            "user" | "assistant" => self.messages += 1,
            _ => self.titles.see(kind, v),
        }
        if kind == "user" && self.prompt.is_empty() && !unspoken(v) {
            self.prompt = prompt(&v["message"]["content"]);
        }
    }

    /// The row of the transcript at `path`; `None` for a headless run (`claude -p`, an SDK's:
    /// every `entrypoint` it names is `sdk-…`), which would crowd out the conversations, or one
    /// without messages. One resumed in the terminal later (an `entrypoint: cli` entry) is a
    /// conversation.
    pub fn past(&self, path: &Path, updated: u64) -> Option<Past> {
        if (self.headless && !self.typed) || self.messages == 0 {
            return None;
        }
        let mut cwd = self.cwd.clone();
        if cwd.is_empty() {
            let dir = path.parent().and_then(Path::file_name);
            cwd = dir.map_or(String::new(), |d| d.to_string_lossy().replace('-', "/"));
        }
        let session = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        Some(Past {
            session: session.unwrap_or_default(),
            cwd,
            title: self.titles.best(),
            prompt: self.prompt.clone(),
            updated,
            messages: self.messages,
            ..Past::default()
        })
    }
}

/// The titles a transcript gives itself, the latest of each kind: one the user named
/// (`custom-title`, `agent-name`), Claude Code's own (`ai-title`), an old `summary`.
#[derive(Default)]
struct Titles {
    custom: String,
    ai: String,
    summary: String,
}

impl Titles {
    fn see(&mut self, kind: &str, v: &Value) {
        let (slot, field) = match kind {
            "custom-title" => (&mut self.custom, "customTitle"),
            "agent-name" => (&mut self.custom, "agentName"),
            "ai-title" => (&mut self.ai, "aiTitle"),
            "summary" => (&mut self.summary, "summary"),
            _ => return,
        };
        let title = str_of(&v[field]);
        if !title.is_empty() {
            *slot = title;
        }
    }

    /// The one named over Claude Code's, over a summary.
    fn best(&self) -> String {
        [&self.custom, &self.ai, &self.summary]
            .into_iter()
            .find(|t| !t.is_empty())
            .cloned()
            .unwrap_or_default()
    }
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_owned()
}

/// A user entry's words: its text, or its first text block; Claude Code's own tags are none.
fn prompt(content: &Value) -> String {
    let text = match content {
        Value::String(s) => s.as_str(),
        Value::Array(blocks) => blocks
            .iter()
            .find_map(|b| (b["type"] == "text").then(|| b["text"].as_str()).flatten())
            .unwrap_or_default(),
        _ => "",
    };
    let text = text.trim();
    if crate::agents::transcript::tagged(text) || text.starts_with("[Request interrupted") {
        return String::new();
    }
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(PROMPT_MAX).collect()
}
