//! Claude Code's skills and custom commands, read where its own `/` menu finds them: the
//! user's and the project's `.claude/skills/*/SKILL.md` and `commands/*.md`, and plugins' skills.

use std::path::{Path, PathBuf};

/// `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
pub fn claude_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude")
        })
}

/// The front matter's `key:` value, unquoted.
fn front(text: &str, key: &str) -> Option<String> {
    let body = text.strip_prefix("---")?;
    let end = body.find("\n---")?;
    body[..end].lines().find_map(|l| {
        let v = l.strip_prefix(key)?.strip_prefix(':')?.trim();
        Some(v.trim_matches(|c| c == '"' || c == '\'').to_string())
    })
}

/// The first sentence of a description, short enough for a menu row.
pub fn short(desc: &str) -> String {
    let d = desc.trim();
    let end = d.find(". ").map(|i| i + 1).unwrap_or(d.len());
    let s = d[..end].trim_end_matches('.');
    if s.chars().count() > 60 {
        format!("{}…", s.chars().take(59).collect::<String>().trim_end())
    } else {
        s.to_string()
    }
}

fn skill_dir(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let Ok(text) = std::fs::read_to_string(e.path().join("SKILL.md")) else {
            continue;
        };
        let name =
            front(&text, "name").unwrap_or_else(|| e.file_name().to_string_lossy().into_owned());
        let desc = front(&text, "description").map(|d| short(&d));
        out.push((format!("{prefix}{name}"), desc.unwrap_or_default()));
    }
}

fn command_dir(dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("md") {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        let first = text
            .lines()
            .find(|l| !l.trim().is_empty() && !l.starts_with("---"));
        let desc = front(&text, "description").unwrap_or_else(|| first.unwrap_or("").into());
        let name = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        out.push((name, short(&desc)));
    }
}

fn plugin_skills(claude: &Path, out: &mut Vec<(String, String)>) {
    let Ok(t) = std::fs::read_to_string(claude.join("plugins/installed_plugins.json")) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else {
        return;
    };
    let Some(map) = v.get("plugins").and_then(|p| p.as_object()) else {
        return;
    };
    for (id, installs) in map {
        let plugin = id.split('@').next().unwrap_or(id);
        for i in installs.as_array().into_iter().flatten() {
            if let Some(p) = i.get("installPath").and_then(|p| p.as_str()) {
                skill_dir(&Path::new(p).join("skills"), &format!("{plugin}:"), out);
            }
        }
    }
}

/// Every skill and custom command by name, with its short line; Claude Code's bundled
/// review skills always.
pub fn claude_skills(claude: &Path, cwd: Option<&Path>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    skill_dir(&claude.join("skills"), "", &mut out);
    command_dir(&claude.join("commands"), &mut out);
    if let Some(c) = cwd {
        skill_dir(&c.join(".claude/skills"), "", &mut out);
        command_dir(&c.join(".claude/commands"), &mut out);
    }
    plugin_skills(claude, &mut out);
    let bundled = [
        ("code-review", "Review the current diff"),
        ("simplify", "Clean up the changed code"),
        ("security-review", "Security review of the pending changes"),
    ];
    for (n, d) in bundled {
        if !out.iter().any(|s| s.0 == n) {
            out.push((n.into(), d.into()));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}
