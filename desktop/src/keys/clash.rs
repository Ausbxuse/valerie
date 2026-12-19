//! The Keys page's clashes, as iter-864's: the chords the user's nvim and tmux configs bind, read
//! (never run) when the settings sheet opens: nvim's Lua (`vim.keymap.set(mode, lhs, …, { desc
//! = … })`, completion tables' `['<C-s>'] = …`) and tmux's root table (`bind -n`, `bind -T root`).
//! The app takes its chords before nvim and the terminal, so an app chord either also binds is a
//! clash, unless tmux's command means what the app does there (his tmux Alt-h, Alt-q … are the
//! app's own keys on purpose).

use std::path::{Path, PathBuf};

use super::bind::{self, Bound};
use crate::term::prefix::{logical_lines, spell, split_words};

/// One chord the user's nvim or tmux takes.
#[derive(Clone, Debug, PartialEq)]
pub struct External {
    pub chord: Bound,
    /// `nvim · insert`, `tmux`.
    pub place: String,
    /// The map's description, or the tmux command.
    pub what: String,
}

/// tmux commands that mean what the app's action does: no clash (iter-864's keymap `tmux` column).
const SAME: &[(&str, &[&str])] = &[
    ("shell.toggle", &["pair-toggle", "pane-manager.sh terminal"]),
    (
        "drawer.toggle",
        &["pair-toggle", "pane-manager.sh terminal"],
    ),
    ("focus.left", &["select-pane -l"]),
    ("focus.right", &["select-pane -r"]),
    ("pane.close", &["pane-manager.sh close"]),
    ("pane.full", &["resize-pane -z"]),
    ("terminal.new", &["workbench.sh new", "pair-toggle"]),
    ("pane.move_prev", &["swap-next"]),
    ("pane.move_next", &["swap-prev"]),
    ("agent.next", &["next-window"]),
    ("agent.prev", &["previous-window"]),
    ("window.1", &["select-window -t 1"]),
    ("window.2", &["select-window -t 2"]),
    ("window.3", &["select-window -t 3"]),
    ("window.4", &["select-window -t 4"]),
    ("window.5", &["select-window -t 5"]),
    ("window.move.1", &["move-window 1", "swap-window -t 1"]),
    ("window.move.2", &["move-window 2", "swap-window -t 2"]),
    ("window.move.3", &["move-window 3", "swap-window -t 3"]),
    ("window.move.4", &["move-window 4", "swap-window -t 4"]),
    ("window.move.5", &["move-window 5", "swap-window -t 5"]),
    ("window.last", &["last-window"]),
    ("window.attention", &["next-agent"]),
    ("window.new", &["new-window"]),
    ("window.close", &["close-window"]),
    ("task.new", &["windowizer"]),
];

/// Whether `e` takes `action`'s chord from nvim or tmux, meaning something else.
pub fn clashes(action: &str, e: &External) -> bool {
    let what = e.what.to_ascii_lowercase();
    let same = SAME.iter().find(|(a, _)| *a == action);
    !(e.place == "tmux" && same.is_some_and(|(_, m)| m.iter().any(|m| what.contains(m))))
}

/// Every chord binding in both configs.
pub fn load() -> Vec<External> {
    let nvim = crate::config::xdg()
        .map(|x| x.join("nvim"))
        .filter(|p| p.is_dir());
    let tmux = crate::term::prefix::config_path();
    let mut files = Vec::new();
    if let Some(dir) = nvim {
        lua_files(&dir, 0, &mut files);
    }
    files.sort();
    let read = |f: &PathBuf| std::fs::read_to_string(f).ok();
    let mut out: Vec<External> = files
        .iter()
        .filter_map(read)
        .flat_map(|t| parse_nvim(&t))
        .collect();
    out.extend(
        tmux.as_ref()
            .and_then(read)
            .map(|t| parse_tmux(&t))
            .unwrap_or_default(),
    );
    out
}

fn lua_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
    {
        let p = e.path();
        if p.is_dir() && depth < 4 && out.len() < 400 {
            lua_files(&p, depth + 1, out);
        } else if p.extension().is_some_and(|x| x == "lua")
            && e.metadata().is_ok_and(|m| m.len() < 1 << 20)
        {
            out.push(p);
        }
    }
}

/// A quoted Lua string at the start of `s` (after blanks): its text and the rest.
fn lua_str(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    let q = s.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let end = s[1..].find(q)? + 1;
    Some((&s[1..end], &s[end + 1..]))
}

/// The `desc = '…'` in `s`.
fn desc_in(s: &str) -> Option<String> {
    let rest = s[s.find("desc")? + 4..].trim_start().strip_prefix('=')?;
    lua_str(rest).map(|(d, _)| d.to_string())
}

/// nvim's `<C-k>`, `<M-x>`, `<A-x>`, `<D-s>` as a chord (a plain key is no chord).
fn nvim_chord(lhs: &str) -> Option<Bound> {
    let inner = lhs.strip_prefix('<')?.strip_suffix('>')?;
    let (mods, key) = inner.rsplit_once('-')?;
    let spelt = mods.split('-').map(|m| match m {
        "A" | "M" => Some("M-"),
        "C" => Some("C-"),
        "S" => Some("S-"),
        "D" => Some("super-"),
        _ => None,
    });
    let mods: String = spelt.collect::<Option<_>>()?;
    let b = bind::parse(&format!("{mods}{key}"))?;
    (b.ctrl || b.alt || b.platform).then_some(b)
}

fn mode_name(m: &str) -> &'static str {
    match m {
        "i" => "insert",
        "v" | "x" => "visual",
        "t" => "terminal",
        "c" => "command line",
        _ => "normal",
    }
}

/// nvim maps whose whole lhs is a Ctrl / Alt / Super chord.
pub fn parse_nvim(text: &str) -> Vec<External> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let code = line.split("--").next().unwrap_or("");
        let found = match code.find("keymap.set(") {
            Some(at) => keymap_set(&code[at + 11..], &lines[i..]),
            None => completion(code.trim_start()),
        };
        let Some((lhs, modes, what)) = found else {
            continue;
        };
        let Some(chord) = nvim_chord(&lhs) else {
            continue;
        };
        let modes: Vec<&str> = modes.iter().map(|m| mode_name(m)).collect();
        out.push(External {
            chord,
            place: format!("nvim · {}", modes.join(", ")),
            what,
        });
    }
    out
}

/// `vim.keymap.set(mode, lhs, rhs, { desc = … })` from after its `(`: lhs, modes, desc (on
/// this line or within the next few, a function body between).
fn keymap_set(rest: &str, lines: &[&str]) -> Option<(String, Vec<String>, String)> {
    let (modes, rest) = match rest.trim_start().strip_prefix('{') {
        Some(r) => {
            let end = r.find('}').unwrap_or(r.len());
            let mut ms = Vec::new();
            let mut s = &r[..end];
            while let Some((m, after)) = lua_str(s) {
                ms.push(m.to_string());
                s = after.trim_start().trim_start_matches(',');
            }
            (ms, &r[(end + 1).min(r.len())..])
        }
        None => lua_str(rest).map(|(m, a)| (vec![m.to_string()], a))?,
    };
    let (lhs, _) = lua_str(rest.trim_start().trim_start_matches(','))?;
    let near = lines.iter().take(14).enumerate();
    let mut near = near.take_while(|(j, l)| *j == 0 || !l.contains("keymap.set("));
    let what = near
        .find_map(|(_, l)| desc_in(l))
        .unwrap_or_else(|| "(no description)".into());
    Some((lhs.to_string(), modes, what))
}

/// A completion menu's key table entry: `['<C-s>'] = …`.
fn completion(t: &str) -> Option<(String, Vec<String>, String)> {
    let (lhs, after) = lua_str(t.strip_prefix('[')?)?;
    (after.trim_start().starts_with(']') && after.contains('='))
        .then(|| (lhs.to_string(), vec!["i".into()], "completion menu".into()))
}

/// tmux's root-table chords: they take the key before the shell.
pub fn parse_tmux(text: &str) -> Vec<External> {
    let mut out = Vec::new();
    for line in logical_lines(text) {
        let w = split_words(&line);
        if !matches!(w.first().map(String::as_str), Some("bind" | "bind-key")) {
            continue;
        }
        let (mut root, mut i) = (false, 1);
        while i < w.len() && w[i].starts_with('-') && w[i].len() > 1 {
            match w[i].as_str() {
                "-n" => root = true,
                "-T" => (root, i) = (w.get(i + 1).is_some_and(|t| t == "root"), i + 1),
                "-N" => i += 1,
                _ => {}
            }
            i += 1;
        }
        let chord = w.get(i).and_then(|k| bind::parse(&spell(k)));
        if let Some(chord) = chord.filter(|_| root) {
            let what = shorten(&w[i + 1..].join(" "));
            out.push(External {
                chord,
                place: "tmux".into(),
                what,
            });
        }
    }
    out
}

/// A tmux command made readable, as iter-864's: a script's name and its argument for
/// `run-shell "~/…/pane-manager.sh close"`, else its first 48 characters.
fn shorten(cmd: &str) -> String {
    let c = cmd.trim();
    if let Some(sh) = c
        .split_whitespace()
        .find(|w| w.trim_matches('"').ends_with(".sh"))
    {
        let name = sh.rsplit('/').next().unwrap_or(sh).trim_matches('"');
        let after = c.split(name).nth(1).unwrap_or("").trim().trim_matches('"');
        let after: String = after.chars().take(28).collect();
        return format!("{name} {after}").trim().to_string();
    }
    let s: String = c.chars().take(48).collect();
    if c.chars().count() > 48 {
        format!("{s}…")
    } else {
        s
    }
}

#[cfg(test)]
#[path = "clash_tests.rs"]
mod tests;
