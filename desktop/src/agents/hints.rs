//! `f` on the conversation: the terminal's hints (`term::hints`: scanner, labels, narrowing) over
//! the thread's lines; a path counts when it reads as one (a `/` or a file extension) even if
//! this machine lacks it, as the agent may name files of another host.

use std::path::Path;

use super::steps::{self, Body, Row, Step};
use crate::term::hints::{Hint, Hints, Target, labels, scan};

/// `name.ext`: a short extension that starts with a letter (not `1.2`, `e.g`, `self.v`).
fn has_extension(p: &Path) -> bool {
    let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    ((2..=5).contains(&ext.len()) || matches!(ext, "c" | "h" | "s"))
        && ext.starts_with(|c: char| c.is_ascii_alphabetic())
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The lines of `rows` a hint may be on, in reading order, as iter-864: a step's file (a
/// subagent's steps too), the agent's and its peers' words and code; not the user's own words,
/// the quiet lines or a command's text.
pub fn lines(rows: &[Row]) -> Vec<String> {
    fn step(s: &Step, out: &mut Vec<String>) {
        match &s.subagent {
            Some(sub) => out.extend(lines(&steps::rows(&sub.steps))),
            None if !s.mono => out.push(s.label.clone()),
            None => {}
        }
    }
    let mut out = Vec::new();
    for row in rows {
        match &row.body {
            Body::Step(s) => step(s, &mut out),
            Body::Group { steps, .. } => steps.iter().for_each(|s| step(s, &mut out)),
            Body::Reply(md) | Body::Peer(_, md) => out.extend(md.lines().map(str::to_owned)),
            _ => {}
        }
    }
    out
}

/// Labels on the targets `lines` name, each target once, in reading order; a hint's `row` is
/// its line's index in `lines`.
pub fn build<'a>(lines: impl Iterator<Item = &'a str>, cwd: &Path) -> Hints {
    let mut found: Vec<(usize, usize, usize, Target)> = Vec::new();
    let strong = |p: &Path| {
        let s = p.to_string_lossy();
        !s.contains("::")
            && (has_extension(p) || (s.contains('/') && !s.contains("//")) || cwd.join(p).exists())
    };
    for (row, line) in lines.enumerate() {
        for (c0, c1, target) in scan(line, strong) {
            let target = match target {
                Target::Path(p, line) => Target::Path(resolve(&p, cwd), line),
                url => url,
            };
            if !found.iter().any(|f| f.3 == target) {
                found.push((row, c0, c1, target));
            }
        }
    }
    let labels = labels(found.len());
    let items = found.into_iter().zip(labels);
    let items = items.map(|((row, c0, c1, target), label)| Hint {
        label,
        row,
        c0,
        c1,
        target,
    });
    Hints {
        items: items.collect(),
        typed: String::new(),
    }
}

/// `path` as the agent meant it: absolute, from home, or from its working folder.
fn resolve(path: &Path, cwd: &Path) -> std::path::PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) => Path::new(&std::env::var_os("HOME").unwrap_or_default()).join(rest),
        Err(_) => cwd.join(path.strip_prefix(".").unwrap_or(path)),
    }
}

/// What a hint's chip says after its label: a file's name (and its line), a URL whole.
pub fn name(target: &Target) -> String {
    match target {
        Target::Url(url) => url.clone(),
        Target::Path(p, line) => {
            let file = p.file_name().map(|n| n.to_string_lossy().into_owned());
            let file = file.unwrap_or_else(|| p.display().to_string());
            line.map_or(file.clone(), |l| format!("{file}:{l}"))
        }
    }
}

/// The hints the typed letters still match.
pub fn shown(h: &Hints) -> impl Iterator<Item = &Hint> {
    h.items.iter().filter(|i| i.label.starts_with(&h.typed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::hints::Step as Did;
    use valerie_proto::agents::{Message, Role, Subagent, Tool, ToolKind};

    fn names(line: &str) -> Vec<String> {
        let h = build(std::iter::once(line), Path::new("/w"));
        h.items.iter().map(|i| name(&i.target)).collect()
    }

    #[test]
    fn finds_paths_and_urls_not_words() {
        let line = "Edited `src/main.rs:41`, see https://example.com/a. Also e.g. 1.2.3 x::y self.v Cargo.toml.";
        let want = ["main.rs:41", "https://example.com/a", "Cargo.toml"];
        assert_eq!(names(line), want);
        assert!(names("plain words, nothing here").is_empty());
        let h = build(["./a/b.txt ~/x.md /etc/hosts"].into_iter(), Path::new("/w"));
        let home = std::env::var("HOME").unwrap_or_default();
        let paths: Vec<_> = h.items.iter().map(|i| i.target.clone()).collect();
        let want = [
            "/w/a/b.txt".into(),
            format!("{home}/x.md"),
            "/etc/hosts".into(),
        ];
        let want: Vec<_> = want
            .into_iter()
            .map(|p| Target::Path(p.into(), None))
            .collect();
        assert_eq!(paths, want);
    }

    #[test]
    fn typing_narrows_then_opens() {
        let lines = ["a.rs b.rs", "a.rs https://x.org"];
        let mut h = build(lines.into_iter(), Path::new("/w"));
        assert_eq!(h.items.len(), 3);
        assert_eq!(h.items[2].row, 1);
        let second = Target::Path("/w/b.rs".into(), None);
        assert_eq!(h.key(h.items[1].label.chars().next()), Did::Open(second));
        let many: Vec<String> = (0..30).map(|i| format!("f{i}.rs")).collect();
        let mut h = build(many.iter().map(String::as_str), Path::new("/"));
        let first = h.items[0].label.chars().next();
        assert_eq!(h.key(first), Did::Stay);
        assert!(shown(&h).count() < 30);
        assert_eq!(h.key(None), Did::Stay);
        assert_eq!(h.key(None), Did::Exit);
    }

    #[test]
    fn steps_their_subagents_and_replies_not_the_users_words() {
        let say = |role, text: &str| Message {
            role,
            text: text.into(),
            ..Default::default()
        };
        let call = |text: &str, tool| Message {
            tool: Some(tool),
            ..say(Role::Tool, text)
        };
        let read = |path: &str| {
            let kind = ToolKind::Read;
            call(
                path,
                Tool {
                    id: path.into(),
                    kind,
                    ..Default::default()
                },
            )
        };
        let shell = Tool {
            id: "x".into(),
            kind: ToolKind::Execute,
            command: "cat e.rs".into(),
            ..Default::default()
        };
        let task = Tool {
            id: "t".into(),
            subagent: Some(Subagent {
                steps: vec![read("/demo/list.rs")],
                ..Default::default()
            }),
            ..Default::default()
        };
        let all = [
            say(Role::User, "look at u.rs"),
            call("Find the list", task),
            say(Role::Assistant, "See `a.rs`:\n\n```\n  b.rs:3\n```"),
            call("cat e.rs", shell),
            read("c.rs"),
        ];
        let lines = lines(&steps::rows(&all));
        let h = build(lines.iter().map(String::as_str), Path::new("/w"));
        let names: Vec<_> = h.items.iter().map(|i| name(&i.target)).collect();
        assert_eq!(names, ["list.rs", "a.rs", "b.rs:3", "c.rs"]);
    }
}
