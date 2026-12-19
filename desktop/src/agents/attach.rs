//! The composer's `@` and `/` menus as state: the token at the caret, the rows for its query
//! (files, folders and other agents; Claude Code's commands and skills), and the text a pick puts in.

use crate::picker::rank::Query;

/// Which menu the token at the caret opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    At,
    Slash,
}

/// What a row does when picked.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// Inserts this text in place of the token.
    Insert(String),
    /// A command Enter sends at once (`/compact`); Tab inserts it.
    Run(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub section: &'static str,
    pub icon: &'static str,
    pub name: String,
    /// Byte offsets into `name` the query matched.
    pub hits: Vec<usize>,
    pub detail: String,
    pub pick: Pick,
}

/// The open menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Popup {
    pub kind: MenuKind,
    /// Byte offset of the `@` / `/` in the composer's text.
    pub start: usize,
    pub rows: Vec<Row>,
    pub sel: usize,
}

impl Popup {
    pub fn step(&mut self, d: isize) {
        let n = self.rows.len() as isize;
        if n > 0 {
            self.sel = (self.sel as isize + d).rem_euclid(n) as usize;
        }
    }

    /// Tab in the `@` menu: the first row of the next group.
    pub fn next_section(&mut self) {
        let Some(cur) = self.rows.get(self.sel).map(|i| i.section) else {
            return;
        };
        let n = self.rows.len();
        if let Some(j) = (1..=n)
            .map(|k| (self.sel + k) % n)
            .find(|&j| self.rows[j].section != cur)
        {
            self.sel = j;
        }
    }
}

/// The token being typed at the caret, if it opens a menu: `@spr` after a space (or at the
/// start), or `/com` when the message starts with it.
pub fn token_at(text: &str, cursor: usize) -> Option<(MenuKind, usize, String)> {
    let before = text.get(..cursor)?;
    if let Some(q) = before.strip_prefix('/')
        && !q.contains(char::is_whitespace)
    {
        return Some((MenuKind::Slash, 0, q.to_string()));
    }
    let at = before.rfind('@')?;
    let q = &before[at + 1..];
    if q.contains(char::is_whitespace) {
        return None;
    }
    let ok = at == 0 || before[..at].ends_with(char::is_whitespace);
    ok.then(|| (MenuKind::At, at, q.to_string()))
}

/// The shared matcher's score and matched byte offsets of `hay`.
fn find(q: &mut Query, hay: &str) -> Option<(u32, Vec<usize>)> {
    let (s, chars) = q.find(hay)?;
    let bytes = hay.char_indices().map(|(b, _)| b).collect::<Vec<_>>();
    Some((
        s,
        chars
            .iter()
            .filter_map(|&c| bytes.get(c).copied())
            .collect(),
    ))
}

/// Another agent as the `@` menu offers it: the mention it inserts, its name, its detail line.
pub struct Other {
    pub mention: String,
    pub name: String,
    pub detail: String,
}

fn file_row(q: &mut Query, rel: &str, dir: bool, n: usize) -> Option<(u32, Row)> {
    let (name, up) = match rel.rfind('/') {
        Some(i) => (&rel[i + 1..], &rel[..i]),
        None => (rel, ""),
    };
    // the name first; a file also by its whole path, which counts less
    let (s, hits) = match find(q, name) {
        Some((s, h)) => (s + 10_000, h),
        None if dir => return None,
        None => (find(q, rel)?.0, Vec::new()),
    };
    let detail = match (dir, up.is_empty()) {
        (false, _) => up.to_string(),
        (true, true) => format!("{n} file{}", if n == 1 { "" } else { "s" }),
        (true, false) => format!("{up} — {n} file{}", if n == 1 { "" } else { "s" }),
    };
    let row = Row {
        section: "Files",
        icon: if dir { "folder" } else { "file" },
        name: if dir {
            format!("{name}/")
        } else {
            name.to_string()
        },
        hits,
        detail,
        pick: Pick::Insert(format!("@{rel} ")),
    };
    Some((s.saturating_sub(if dir { 50 } else { 0 }), row))
}

/// The `@` menu: the best three files and folders, then the other agents (those matching,
/// then the rest: two always show).
pub fn at_rows(query: &str, files: &[String], agents: &[Other]) -> Vec<Row> {
    let mut q = Query::text(query);
    let mut dirs: std::collections::BTreeMap<&str, usize> = Default::default();
    for f in files {
        let mut p = f.as_str();
        while let Some(i) = p.rfind('/') {
            p = &p[..i];
            *dirs.entry(p).or_default() += 1;
        }
    }
    let mut scored: Vec<(u32, Row)> = Vec::new();
    for f in files {
        scored.extend(file_row(&mut q, f, false, 0));
    }
    for (d, n) in &dirs {
        scored.extend(file_row(&mut q, d, true, *n));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    let mut out: Vec<Row> = scored.into_iter().take(3).map(|(_, r)| r).collect();
    let found: Vec<_> = agents.iter().map(|a| find(&mut q, &a.name)).collect();
    let hit = found.iter().filter(|m| m.is_some()).count();
    let order = (0..agents.len()).filter(|&i| found[i].is_some());
    let order = order.chain((0..agents.len()).filter(|&i| found[i].is_none()));
    for i in order.take(2.max(hit.min(4))) {
        let a = &agents[i];
        out.push(Row {
            section: "Agents",
            icon: "bot",
            name: a.name.clone(),
            hits: found[i].clone().map(|(_, h)| h).unwrap_or_default(),
            detail: a.detail.clone(),
            pick: Pick::Insert(format!("{} ", a.mention)),
        });
    }
    out
}

/// Claude Code's own commands the menu offers, with icon and line.
const COMMANDS: [(&str, &str, &str); 6] = [
    ("/compact", "shrink", "Summarise the thread to free room"),
    ("/clear", "trash", "Start over in this project"),
    ("/model", "cpu", "Model and effort"),
    ("/resume", "hist", "Open a past conversation"),
    (
        "/logout",
        "lock",
        "Sign out; finish in the agent's terminal",
    ),
    ("/login", "shield", "Sign in again, in the agent's terminal"),
];

/// The `/` menu: the agent's commands, then up to eight skills (`(name, description)`).
pub fn slash_rows(query: &str, skills: &[(String, String)]) -> Vec<Row> {
    let mut q = Query::text(query);
    let shift = |h: Vec<usize>| h.iter().map(|b| b + 1).collect::<Vec<_>>();
    let mut out = Vec::new();
    for (name, icon, detail) in COMMANDS {
        if let Some((_, hits)) = find(&mut q, &name[1..]) {
            // the agent's own pickers (model, resume) open in its terminal: inserted only; a
            // login goes at once and its terminal opens beside it (agentterm)
            let runs = matches!(name, "/compact" | "/clear" | "/logout" | "/login");
            out.push(Row {
                section: "Commands",
                icon,
                name: name.into(),
                hits: shift(hits),
                detail: detail.into(),
                pick: if runs {
                    Pick::Run(name.into())
                } else {
                    Pick::Insert(format!("{name} "))
                },
            });
        }
    }
    let mut sk: Vec<(u32, Row)> = skills
        .iter()
        .filter_map(|(n, d)| {
            let (score, hits) = find(&mut q, n)?;
            let name = format!("/{n}");
            let pick = Pick::Run(name.clone());
            let row = Row {
                section: "Your skills",
                icon: "wand",
                name,
                hits: shift(hits),
                detail: d.clone(),
                pick,
            };
            Some((score, row))
        })
        .collect();
    if !query.is_empty() {
        sk.sort_by_key(|b| std::cmp::Reverse(b.0));
    }
    out.extend(sk.into_iter().take(8).map(|(_, r)| r));
    out
}

/// `text` with the token `start..cursor` replaced by `with`, and the caret after it.
pub fn replace(text: &str, start: usize, cursor: usize, with: &str) -> (String, usize) {
    let end = cursor.min(text.len()).max(start);
    let mut t = text.to_string();
    t.replace_range(start..end, with);
    (t, start + with.len())
}

#[cfg(test)]
#[path = "attach_tests.rs"]
mod tests;
