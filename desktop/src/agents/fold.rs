//! What a folded run of steps says: each step's class (a shell command that only looks counts
//! as reading, searching or listing) and the summary line ("Read 4 files · searched 2×").

use std::collections::BTreeMap;

use valerie_proto::agents::ToolKind;

use super::steps::Step;

/// What a step counts as in a fold's summary, in the summary's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fold {
    Read,
    Search,
    List,
    Fetch,
    Think,
    Command,
    Tool,
}

fn fold_class(s: &Step) -> Fold {
    match s.kind {
        ToolKind::Read => Fold::Read,
        ToolKind::Search => Fold::Search,
        ToolKind::Fetch => Fold::Fetch,
        ToolKind::Think => Fold::Think,
        ToolKind::Execute if s.mono => command_class(&s.label),
        ToolKind::Execute => Fold::Command,
        ToolKind::Edit | ToolKind::Other => Fold::Tool,
    }
}

/// "Read 4 files · searched 2× · ran 3 commands", the first word capitalised.
pub fn summary(steps: &[Step]) -> String {
    let mut counts: BTreeMap<Fold, usize> = BTreeMap::new();
    for s in steps {
        *counts.entry(fold_class(s)).or_default() += 1;
    }
    let parts: Vec<String> = counts.into_iter().map(|(f, n)| fold_words(f, n)).collect();
    let line = parts.join(" · ");
    let mut chars = line.chars();
    chars
        .next()
        .map(|f| f.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn fold_words(fold: Fold, n: usize) -> String {
    match fold {
        Fold::Read => format!("read {}", plural(n, "file", "files")),
        Fold::Search if n == 1 => "searched once".into(),
        Fold::Search => format!("searched {n}×"),
        Fold::List => format!("listed {}", plural(n, "folder", "folders")),
        Fold::Fetch => format!("fetched {}", plural(n, "page", "pages")),
        Fold::Think => format!("ran {}", plural(n, "subagent", "subagents")),
        Fold::Command => format!("ran {}", plural(n, "command", "commands")),
        Fold::Tool => format!("used {}", plural(n, "tool", "tools")),
    }
}

/// A shell command that only looks (cat, sed -n, rg, ls, …) counts as reading, searching or
/// listing; anything else is a command.
pub fn command_class(cmd: &str) -> Fold {
    let mut best: Option<Fold> = None;
    // `2>&1` is a redirection, not a background `&`
    let cmd = cmd.replace(">&", "> ");
    for seg in cmd.split([';', '|', '&', '\n']) {
        let mut words = seg
            .split_whitespace()
            .filter(|w| !w.contains('=') || w.starts_with('-'));
        let Some(word) = words.next() else { continue };
        let word = word.rsplit('/').next().unwrap_or(word);
        let class = match (word, words.next()) {
            ("cd" | "echo" | "printf" | "true" | "pwd" | ">" | "2>/dev/null", _) => continue,
            ("sed", Some("-n")) => Fold::Read,
            ("git", Some("grep")) => Fold::Search,
            ("git", Some("status" | "log" | "diff" | "show" | "blame" | "ls-files" | "branch")) => {
                Fold::Read
            }
            (w, _) if READS.contains(&w) => Fold::Read,
            (w, _) if SEARCHES.contains(&w) => Fold::Search,
            ("ls" | "tree" | "du" | "exa" | "eza", _) => Fold::List,
            _ => return Fold::Command,
        };
        best = Some(match best {
            Some(b) if b == Fold::Search || class == Fold::Search => Fold::Search,
            Some(b) if b == Fold::Read || class == Fold::Read => Fold::Read,
            _ => class,
        });
    }
    best.unwrap_or(Fold::Command)
}

const READS: &[&str] = &[
    "cat", "head", "tail", "less", "bat", "nl", "wc", "file", "stat", "readlink", "realpath", "jq",
    "sort", "uniq", "cut", "tr", "column",
];
const SEARCHES: &[&str] = &["grep", "rg", "ag", "find", "fd", "fzf", "which", "whereis"];
