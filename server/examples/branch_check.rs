//! Read-only check of the branch reader on real transcripts: every session under the given
//! `projects` folder read whole (every line) and by its active branch; lists the sessions
//! whose shown prompts and replies differ, with each prompt the branch hides; and those whose
//! background shells left running (`shells`) are not the calls the conversation shows running.

use std::path::{Path, PathBuf};

use valerie_proto::agents::ToolState;
use valerie_proto::{Message, Role};
use valerie_server::agents::shells::Shells;
use valerie_server::agents::transcript::{conversation, Tail};

fn main() {
    let home = std::env::var("HOME").unwrap_or_default();
    let projects = std::env::args()
        .nth(1)
        .map_or_else(|| Path::new(&home).join(".claude/projects"), PathBuf::from);
    let (mut total, mut differ, mut timed, mut thought) = (0, 0, 0, 0);
    let (mut shells, mut left, mut disagree) = (Shells::default(), 0, 0);
    for path in sessions(&projects) {
        let Ok(mut bytes) = std::fs::read(&path) else {
            continue;
        };
        bytes.push(b'\n');
        total += 1;
        let mut every = Tail::default();
        let all = shown(conversation(every.feed(&bytes)));
        let read = conversation(Tail::whole(&bytes).1);
        let counted = shells.count(&path, None);
        let running = read.iter().filter_map(|m| m.tool.as_ref());
        let running = running.filter(|t| t.background && t.state == ToolState::Running);
        let shown_running = running.count() as u32;
        left += u32::from(counted > 0);
        if counted != shown_running {
            disagree += 1;
            println!(
                "{}: {counted} shells left running, {shown_running} shown",
                path.display()
            );
        }
        let replies = read.iter().filter(|m| m.role == Role::Assistant);
        timed += replies.clone().filter(|m| m.turn_ms > 0).count();
        thought += replies.filter(|m| m.thought_ms >= 1000).count();
        let branch = shown(read);
        if all != branch {
            differ += 1;
            report(&path, &all, &branch);
        }
    }
    println!("branch_check: {total} sessions, {differ} differ");
    println!("branch_check: {left} with shells left running, {disagree} counted unlike shown");
    println!(
        "branch_check: {timed} replies timed into their turn, {thought} after a second's thought"
    );
}

/// `projects/<dir>/<session>.jsonl` (subagent transcripts live deeper and aren't sessions).
fn sessions(projects: &Path) -> Vec<PathBuf> {
    let dirs = std::fs::read_dir(projects).into_iter().flatten().flatten();
    let files = dirs.filter_map(|d| std::fs::read_dir(d.path()).ok());
    let mut out: Vec<PathBuf> = files
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    out.sort();
    out
}

/// The prompts and replies as words, tagged by who said them.
fn shown(messages: Vec<Message>) -> Vec<(bool, String)> {
    messages
        .into_iter()
        .filter(|m| matches!(m.role, Role::User | Role::Assistant) && m.tool.is_none())
        .map(|m| (m.role == Role::User, m.text))
        .collect()
}

/// The session's counts and the first prompts only the whole reading shows.
fn report(path: &Path, all: &[(bool, String)], branch: &[(bool, String)]) {
    println!(
        "{}: {} messages whole, {} on the branch",
        path.display(),
        all.len(),
        branch.len()
    );
    let hidden = all.iter().filter(|m| m.0 && !branch.contains(m));
    for (_, text) in hidden.take(5) {
        let head: String = text.chars().take(60).collect();
        println!("  hidden prompt: {head:?}");
    }
}
