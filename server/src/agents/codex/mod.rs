//! Codex agents beside Claude Code's: found by their processes, read from their rollouts, and
//! answered, queued and stopped through their tmux panes, in the same `proto` agent model.

pub mod find;
pub mod follow;
pub mod items;
pub mod rollout;
pub mod scan;
pub mod screen;
pub mod send;
pub mod watch;

use std::path::{Path, PathBuf};

/// Codex's folder: `$CODEX_HOME`, or `.codex` beside Claude Code's folder (`~/.codex`).
pub fn home(claude_dir: &Path) -> PathBuf {
    if let Some(dir) = std::env::var_os("CODEX_HOME").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    claude_dir.parent().unwrap_or(claude_dir).join(".codex")
}
