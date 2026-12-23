//! Which transcript lines belong to the conversation's active branch: Claude Code's rewind
//! hangs the new prompt off an earlier line (`parentUuid`), abandoning the turns after it.
//!
//! A line is abandoned when it lies under an answered prompt (one with a child) whose parent
//! also holds a prompt on the active chain: the prompt sent in its place. Parallel tool
//! results and queued prompts are siblings too, but they aren't answered prompts, so they stay.
//! A compaction starts a new root (`parentUuid` null); its `logicalParentUuid` links it on.

use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Tree {
    parent: HashMap<String, String>,
    children: HashMap<String, Vec<String>>,
    prompts: HashSet<String>,
    newest: Option<String>,
    /// A prompt hangs off a line that was never added (the file was read from its middle).
    lost: bool,
}

impl Tree {
    /// Adds a line; true when it is a prompt that forks the conversation (a sibling prompt
    /// was already answered), so what is shown must be rebuilt.
    pub fn add(&mut self, uuid: &str, parent: Option<&str>, prompt: bool) -> bool {
        let mut forks = false;
        if let Some(p) = parent {
            self.lost |= prompt && self.newest.is_some() && !self.has(p);
            let siblings = self.children.get(p).map(Vec::as_slice).unwrap_or_default();
            forks = prompt && siblings.iter().any(|s| self.answered_prompt(s));
            self.parent.insert(uuid.to_owned(), p.to_owned());
            self.children
                .entry(p.to_owned())
                .or_default()
                .push(uuid.to_owned());
        }
        if prompt {
            self.prompts.insert(uuid.to_owned());
        }
        self.newest = Some(uuid.to_owned());
        forks
    }

    /// Whether a prompt answers a line before the first one added: only the whole file tells
    /// which turns it replaced.
    pub fn lost(&self) -> bool {
        self.lost
    }

    fn has(&self, uuid: &str) -> bool {
        self.parent.contains_key(uuid)
            || self.children.contains_key(uuid)
            || self.newest.as_deref() == Some(uuid)
    }

    fn answered_prompt(&self, uuid: &str) -> bool {
        self.prompts.contains(uuid) && self.children.contains_key(uuid)
    }

    /// Every line under an answered prompt that a later prompt on the active chain (from the
    /// newest line back to the root) replaced: same parent, so a rewind.
    pub fn abandoned(&self) -> HashSet<String> {
        let mut stack = Vec::new();
        let mut at = self.newest.clone();
        while let Some(u) = at {
            at = self.parent.get(&u).cloned();
            let (Some(p), true) = (&at, self.prompts.contains(&u)) else {
                continue;
            };
            let siblings = self.children.get(p).map(Vec::as_slice).unwrap_or_default();
            let replaced = siblings
                .iter()
                .filter(|s| **s != u && self.answered_prompt(s));
            stack.extend(replaced.cloned());
        }
        let mut out = HashSet::new();
        while let Some(u) = stack.pop() {
            if let Some(kids) = self.children.get(&u) {
                stack.extend(kids.iter().cloned());
            }
            out.insert(u);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(lines: &[(&str, Option<&str>, bool)]) -> (Tree, Vec<bool>) {
        let mut t = Tree::default();
        let forks = lines.iter().map(|(u, p, q)| t.add(u, *p, *q)).collect();
        (t, forks)
    }

    fn sorted(set: HashSet<String>) -> Vec<String> {
        let mut v: Vec<String> = set.into_iter().collect();
        v.sort();
        v
    }

    #[test]
    fn a_rewound_turn_is_abandoned() {
        let (t, forks) = tree(&[
            ("p1", None, true),
            ("a1", Some("p1"), false),
            ("p2", Some("a1"), true),
            ("a2", Some("p2"), false),
            ("r2", Some("a2"), false),
            ("p2b", Some("a1"), true),
            ("a2b", Some("p2b"), false),
        ]);
        assert_eq!(forks, [false, false, false, false, false, true, false]);
        assert_eq!(sorted(t.abandoned()), ["a2", "p2", "r2"]);
    }

    #[test]
    fn parallel_tool_results_and_queued_prompts_stay() {
        let (t, forks) = tree(&[
            ("p1", None, true),
            ("t1", Some("p1"), false),
            ("t2", Some("t1"), false),
            ("res1", Some("t1"), false),
            ("res2", Some("t2"), false),
            ("q1", Some("res2"), true),
            ("p2", Some("res2"), true),
            ("a2", Some("p2"), false),
        ]);
        assert!(forks.iter().all(|f| !f));
        assert!(t.abandoned().is_empty());
    }

    /// A real-shaped transcript: parallel tool calls, then a prompt rewound and sent anew.
    const FORKED: &str = include_str!("../../tests/fixtures/forked.jsonl");

    fn words(entries: Vec<super::super::transcript::Entry>) -> Vec<String> {
        let messages = super::super::transcript::conversation(entries);
        messages
            .into_iter()
            .map(|m| m.text)
            .filter(|t| !t.is_empty())
            .collect()
    }

    #[test]
    fn only_the_active_branch_is_shown_and_a_rewind_is_noticed_as_it_arrives() {
        use super::super::transcript::Tail;
        let (tail, entries) = Tail::whole(FORKED.as_bytes());
        assert!(!tail.forked());
        let shown = words(entries);
        assert!(shown.contains(&"delete c instead".to_owned()), "{shown:?}");
        assert!(!shown.iter().any(|t| t == "delete b" || t == "Deleted b."));
        assert!(shown.contains(&"Three files: a, b, c.".to_owned()));
        let lines: Vec<&str> = FORKED.lines().collect();
        let cut = lines.iter().position(|l| l.contains("delete c")).unwrap();
        let (mut tail, _) = Tail::whole(format!("{}\n", lines[..cut].join("\n")).as_bytes());
        assert!(!tail.forked());
        tail.feed(format!("{}\n", lines[cut]).as_bytes());
        assert!(tail.forked());
    }

    #[test]
    fn compactions_and_side_lines_hide_nothing() {
        use super::super::transcript::Tail;
        let bytes = include_str!("../../tests/fixtures/compacted.jsonl").as_bytes();
        let mut every = Tail::default();
        let all = words(every.feed(bytes));
        assert!(all.contains(&"first question".to_owned()), "{all:?}");
        assert!(
            !all.iter().any(|w| w.starts_with("This session")),
            "{all:?}"
        );
        assert_eq!(words(Tail::whole(bytes).1), all);
    }
}
