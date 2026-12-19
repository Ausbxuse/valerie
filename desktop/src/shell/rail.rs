//! The rail's pieces for its tiles (`deskrail` lays them out, one per window): an agent's
//! monogram, its state dot (iter-864's solid marks: blue while it works, amber when it asks,
//! green once it finished until it's opened), the name tip.

use gpui::{Div, Hsla, SharedString, Window, div, prelude::*, px};
use valerie_proto::status::Report;
use valerie_proto::{Agent, Status};

use crate::fonts;
use crate::theme::{Theme, size};

/// The first four letters of the name, lower case, separators left out ("nix-config" → "nixc").
pub fn monogram(name: &str) -> String {
    letters(name).take(4).collect()
}

/// Each window's monogram from its agent's name and machine: names are told apart within one
/// machine only (`alike`), so the same name on two machines reads the same on each one's rail.
pub fn monograms(tiles: &[(&str, &str)]) -> Vec<String> {
    let mut out = vec![String::new(); tiles.len()];
    let mut machines: Vec<&str> = tiles.iter().map(|t| t.1).collect();
    machines.dedup();
    machines.sort_unstable();
    machines.dedup();
    for machine in machines {
        let at: Vec<usize> = (0..tiles.len())
            .filter(|&i| tiles[i].1 == machine)
            .collect();
        let names: Vec<&str> = at.iter().map(|&i| tiles[i].0).collect();
        for (&i, m) in at.iter().zip(alike(&names)) {
            out[i] = m;
        }
    }
    out
}

/// Each name's monogram, two that would read the same told apart whatever the rail order
/// (iter-864's mono2). In a clashing group each name keeps its first three letters and adds one
/// of its later letters, consonants first, then vowels, then digits. Pass 1: a name takes its
/// earliest consonant no other name in the group contains ("demo-codex-asks" beside
/// "demo-asks": c), unless another tile has that monogram. Pass 2: the rest, alphabetically,
/// take their earliest candidate no tile has ("demo-asks": s). Identical names take digits.
fn alike(names: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = names.iter().map(|n| monogram(n)).collect();
    let lower: Vec<String> = names.iter().map(|n| letters(n).collect()).collect();
    let colliding: Vec<usize> = (0..out.len())
        .filter(|&i| !lower[i].is_empty() && (0..out.len()).any(|j| j != i && out[j] == out[i]))
        .collect();
    let mut taken: Vec<String> = (0..out.len())
        .filter(|i| !colliding.contains(i))
        .map(|i| out[i].clone())
        .collect();
    let defaults = out.clone();
    let mut todo = Vec::new();
    for &i in &colliding {
        let group: Vec<usize> = (colliding.iter().copied())
            .filter(|&j| j != i && defaults[j] == defaults[i])
            .collect();
        if group.iter().any(|&j| lower[j] == lower[i]) {
            todo.push(i);
            continue;
        }
        let (first, cands) = parts(&lower[i]);
        let distinct = (cands.iter().copied())
            .filter(|&c| c.is_alphabetic() && !vowel(c))
            .find(|&c| group.iter().all(|&j| !lower[j].contains(c)));
        match distinct
            .map(|c| format!("{first}{c}"))
            .filter(|m| !taken.contains(m))
        {
            Some(m) => {
                taken.push(m.clone());
                out[i] = m;
            }
            None => todo.push(i),
        }
    }
    todo.sort_by(|&a, &b| lower[a].cmp(&lower[b]).then(a.cmp(&b)));
    for i in todo {
        let (first, cands) = parts(&lower[i]);
        let twin = (colliding.iter()).any(|&j| j != i && lower[j] == lower[i]);
        let cands: Vec<char> = if twin { ('1'..='9').collect() } else { cands };
        let free = (cands.iter().map(|c| format!("{first}{c}"))).find(|m| !taken.contains(m));
        if let Some(m) = free {
            taken.push(m.clone());
            out[i] = m;
        }
    }
    out
}

fn vowel(c: char) -> bool {
    "aeiouyáàâäéèêëíìîïóòôöúùûü".contains(c)
}

/// A name's (letters only, lower case) first three letters and its candidates for the fourth:
/// the later letters, consonants first in order, then vowels, then digits.
fn parts(all: &str) -> (String, Vec<char>) {
    let first: String = all.chars().take(3).collect();
    let rest: Vec<char> = all.chars().skip(3).collect();
    let pick =
        |f: &dyn Fn(char) -> bool| rest.iter().copied().filter(|&c| f(c)).collect::<Vec<_>>();
    let mut cands = pick(&|c| c.is_alphabetic() && !vowel(c));
    cands.extend(pick(&|c| c.is_alphabetic() && vowel(c)));
    cands.extend(pick(&|c| !c.is_alphabetic()));
    (first, cands)
}

fn letters(name: &str) -> impl Iterator<Item = char> + '_ {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
}

/// The dot's colour: working, asking, finished and unseen; idle and seen shows none. Solid, as
/// iter-864's: nothing animates, so an idle rail asks for no frames.
pub(super) fn mark(agent: &Agent, report: &Report, theme: &Theme) -> Option<Hsla> {
    match agent.status {
        Status::Busy => Some(theme.mark_work),
        Status::Waiting => Some(theme.mark_need),
        Status::Idle => report
            .meter(&agent.id())
            .is_some_and(|m| m.unread())
            .then_some(theme.mark_done),
    }
}

/// A window's dot with a terminal's alert on top (iter-864 `with_alert`): an agent's working or
/// asking colour stays, otherwise it turns amber, as a tmux bell does.
pub(super) fn with_alert(dot: Option<Hsla>, alert: bool, theme: &Theme) -> Option<Hsla> {
    match dot {
        Some(c) if !alert || c != theme.mark_done => Some(c),
        _ if alert => Some(theme.mark_need),
        none => none,
    }
}

/// The dot at the tile's top-right corner, its ring `DOT_OVER` past the tile's edges.
pub(super) fn dot(colour: Hsla, theme: &Theme) -> Div {
    let outer = size::DOT() + 2.0 * size::DOT_RING();
    let corner = -size::DOT_OVER();
    let ring = div()
        .size(px(outer))
        .rounded_full()
        .bg(theme.bar_frame)
        .p(px(size::DOT_RING()));
    let dot = div().size(px(size::DOT())).rounded_full().bg(colour);
    ring.absolute().top(px(corner)).right(px(corner)).child(dot)
}

pub(crate) struct Tip(pub(crate) SharedString);

impl Render for Tip {
    fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        // iter-864's tip inverts with the theme; in light the frame's own colour hid it
        let (bg, fg) = match theme.dark {
            true => (theme.bar_frame, theme.bar_fg),
            false => (theme.bar_fg, theme.bar_frame),
        };
        div()
            .px_2()
            .py_1()
            .rounded(px(6.))
            .bg(bg)
            .text_color(fg)
            .text_size(px(11.))
            .font_family(fonts::SANS)
            .child(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{monogram, monograms};

    #[test]
    fn first_letters() {
        for (name, want) in [
            ("nix-config-df", "nixc"),
            ("gpu-001", "gpu0"),
            ("A", "a"),
            ("--", ""),
        ] {
            assert_eq!(monogram(name), want, "{name}");
        }
    }

    #[test]
    fn alike_names_told_apart() {
        for (names, want) in [
            (&["demo-asks", "demo-codex-asks"][..], &["dems", "demc"][..]),
            (&["demo-codex-asks", "demo-asks"], &["demc", "dems"]),
            (
                &["valkrie-37", "valkrie-3b", "nix-config"],
                &["valk", "valb", "nixc"],
            ),
            (
                &["valerie", "valkrie", "nix-config", "org"],
                &["vale", "valk", "nixc", "org"],
            ),
            (&["agent-hub", "agent-cli"], &["ageh", "agec"]),
            (&["proj", "proj", "agent-hub"], &["pro1", "pro2", "agen"]),
            (&["a", "a"], &["a1", "a2"]),
            (&["--", "!"], &["", ""]),
        ] {
            let tiles: Vec<(&str, &str)> = names.iter().map(|n| (*n, "desk")).collect();
            assert_eq!(monograms(&tiles), want, "{names:?}");
        }
    }

    /// Names are told apart within one machine only: the same name on two machines reads the
    /// same; twins on one machine take digits.
    #[test]
    fn names_told_apart_within_a_machine_only() {
        for (tiles, want) in [
            ("valkrie@desk valkrie@hub1", "valk valk"),
            (
                "valkrie@desk valkrie@hub1 valkrie@gpu-001",
                "valk valk valk",
            ),
            ("valkrie@desk valkrie@desk", "val1 val2"),
            ("valkrie@desk valkrie@hub1 valkrie@desk", "val1 valk val2"),
            (
                "valkrie@desk valkrie@hub1 valkrie-37@desk",
                "valk valk valr",
            ),
            (
                "demo-asks@desk demo-asks@hub1 demo-codex-asks@hub1",
                "demo dems demc",
            ),
        ] {
            let tiles: Vec<(&str, &str)> = (tiles.split(' '))
                .map(|t| t.split_once('@').unwrap())
                .collect();
            let want: Vec<&str> = want.split(' ').collect();
            assert_eq!(monograms(&tiles), want, "{tiles:?}");
        }
    }
}
