//! Vimium's normal-mode keys as a small state machine, for a page with no text input focused
//! (`Event::Editable`); every key it does not name goes to the page as is.

use crate::keys::local::{Group, Key, find, group, k, starts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vim {
    /// `j` / `k` (+1 down), `h` / `l` sideways.
    Lines(i32),
    Columns(i32),
    /// `d` / `u`: half a page.
    Half(i32),
    /// `gg` / `G`.
    Top,
    Bottom,
    /// `H` / `L`.
    Back,
    Forward,
    /// `r`.
    Reload,
    /// `o` / `O`: the address field, empty (`new`: the page opens in a new tab). `ge` / `gE`:
    /// with this page's address to edit.
    Open {
        new: bool,
    },
    EditUrl {
        new: bool,
    },
    /// `yy`: this page's address to the clipboard.
    CopyUrl,
    /// `f` / `F`: link hints (`F`: the link opens in a new tab).
    Hints {
        new: bool,
    },
    /// `/`: find in page; `n` / `N`: the next / previous match.
    Find,
    FindNext {
        forward: bool,
    },
    /// `gt` / `]`, `gT` / `[`: the next / previous tab, wrapping round; `{n}gt`: tab n.
    TabNext,
    TabPrev,
    TabGo(usize),
    /// `x`: close the tab. `X`: reopen the last closed.
    TabClose,
    TabReopen,
    /// `gi`: the first text input.
    FocusInput,
    /// `gu`: one level up the address's path.
    Up,
    /// `ga`: the selection (else the page) to the window's agent, as a card.
    Context,
    /// `gp`: the page's video in mpv.
    Player,
    /// A prefix (`g`, `y`) waits for its second key.
    Pending,
    /// An unknown second key after a prefix: swallowed.
    Nothing,
    /// Not ours: the page's.
    Pass,
}

#[derive(Default, Debug)]
pub struct VimKeys {
    pending: Option<char>,
    /// `{n}` typed before `gt`.
    count: usize,
}

impl VimKeys {
    /// One key: `text` is what it types (`"j"`, `"G"`), None for keys that type nothing;
    /// `chord`: Ctrl held.
    pub fn feed(&mut self, text: Option<&str>, chord: bool) -> Vim {
        let p = self.pending.take();
        let count = std::mem::take(&mut self.count);
        let Some(t) = text.filter(|_| !chord) else {
            return if p.is_some() { Vim::Nothing } else { Vim::Pass };
        };
        if t.chars().count() != 1 {
            return Vim::Pass;
        }
        if let Some(p) = p {
            let seq = format!("{p}{t}");
            if seq == "gt" && count > 0 {
                return Vim::TabGo(count);
            }
            return find_vim(&seq).unwrap_or(Vim::Nothing);
        }
        if starts(PAGE, t) || starts(TABS, t) {
            self.pending = t.chars().next();
            self.count = if t == "g" { count } else { 0 };
            return Vim::Pending;
        }
        match t.chars().next() {
            Some(c @ '0'..='9') if c != '0' || count > 0 => {
                let digit = c as usize - '0' as usize;
                self.count = (count * 10 + digit).min(9999);
                Vim::Nothing
            }
            _ => find_vim(t).unwrap_or(Vim::Pass),
        }
    }

    pub fn reset(&mut self) {
        (self.pending, self.count) = (None, 0);
    }
}

fn find_vim(key: &str) -> Option<Vim> {
    find(PAGE, key).or_else(|| find(TABS, key))
}

/// The page's keys (typed text: `G` is shift+g; `gg` a sequence).
const PAGE: &[Key<Vim>] = &[
    k(&["j"], Vim::Lines(1), "Scroll down"),
    k(&["k"], Vim::Lines(-1), "Scroll up"),
    k(&["h"], Vim::Columns(-1), "Scroll left"),
    k(&["l"], Vim::Columns(1), "Scroll right"),
    k(&["d"], Vim::Half(1), "Half a page down"),
    k(&["u"], Vim::Half(-1), "Half a page up"),
    k(&["gg"], Vim::Top, "Top"),
    k(&["G"], Vim::Bottom, "Bottom"),
    k(&["H"], Vim::Back, "Back"),
    k(&["L"], Vim::Forward, "Forward"),
    k(&["r"], Vim::Reload, "Reload"),
    k(&["f"], Vim::Hints { new: false }, "Open a link"),
    k(&["F"], Vim::Hints { new: true }, "Open a link in a new tab"),
    k(&["/"], Vim::Find, "Find"),
    k(&["n"], Vim::FindNext { forward: true }, "Next match"),
    k(&["N"], Vim::FindNext { forward: false }, "Previous match"),
    k(&["gi"], Vim::FocusInput, "First text input"),
    k(&["ga"], Vim::Context, "Selection or page to the agent"),
    k(&["gp"], Vim::Player, "The page's video in mpv"),
];

/// The address and tab keys.
const TABS: &[Key<Vim>] = &[
    k(&["o"], Vim::Open { new: false }, "Open an address"),
    k(&["O"], Vim::Open { new: true }, "Open in a new tab"),
    k(&["ge"], Vim::EditUrl { new: false }, "Edit the address"),
    k(
        &["gE"],
        Vim::EditUrl { new: true },
        "Edit the address into a new tab",
    ),
    k(&["yy"], Vim::CopyUrl, "Copy the address"),
    k(&["gu"], Vim::Up, "Up a level"),
    k(&["gt", "]"], Vim::TabNext, "Next tab ({n}gt: tab n)"),
    k(&["gT", "["], Vim::TabPrev, "Previous tab"),
    k(&["x"], Vim::TabClose, "Close the tab"),
    k(&["X"], Vim::TabReopen, "Reopen the last closed"),
];

/// The browser's Ctrl chords, in a text input too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chord {
    Copy,
    Paste,
    Reload,
    Address,
    NewTab,
    Zoom,
    Bookmark,
}

/// The chords, spelled as `chord_name` spells a keystroke.
pub const CHORDS: &[Key<Chord>] = &[
    k(&["ctrl+l"], Chord::Address, "Edit the address"),
    k(&["ctrl+t"], Chord::NewTab, "New tab"),
    k(
        &["ctrl+d"],
        Chord::Bookmark,
        "Bookmark the page (again: remove)",
    ),
    k(&["ctrl+r", "f5"], Chord::Reload, "Reload"),
    k(&["ctrl+c"], Chord::Copy, "Copy the selection"),
    k(&["ctrl+v"], Chord::Paste, "Paste"),
    k(
        &["ctrl+=", "ctrl++", "ctrl+-", "ctrl+0"],
        Chord::Zoom,
        "Zoom in, out, reset",
    ),
];

/// A keystroke's spelling in `CHORDS`: `ctrl+l` with Ctrl held, else the key's name.
pub fn chord_name(key: &str, control: bool) -> String {
    match control {
        true => format!("ctrl+{key}"),
        false => key.to_string(),
    }
}

/// The browser's keys, as the keys panel lists them.
pub fn groups() -> Vec<Group> {
    let mut tabs = group("Address and tabs", TABS);
    tabs.1.extend(group("", CHORDS).1);
    vec![group("Page", PAGE), tabs]
}

/// `gu`: the address one path level up (`https://a.b/c/d/` → `https://a.b/c/`), query and
/// fragment dropped first; the site's root stays the root.
pub fn parent_url(url: &str) -> Option<String> {
    let base = url.split(['?', '#']).next().unwrap_or(url);
    let scheme_end = base.find("://").map(|i| i + 3)?;
    let path_start = base[scheme_end..].find('/').map(|i| i + scheme_end)?;
    let path = base[path_start..].trim_end_matches('/');
    if path.is_empty() {
        return (base.len() != url.len()).then(|| format!("{}/", &base[..path_start]));
    }
    let cut = path.rfind('/').unwrap_or(0);
    Some(format!("{}{}/", &base[..path_start], &path[..cut]))
}

/// The next page zoom up or down (Chromium's steps), or the default for Ctrl-0.
pub fn zoom_step(z: f32, key: &str, default: f32) -> Option<f32> {
    const STEPS: [f32; 13] = [
        0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0,
    ];
    match key {
        "0" => Some(default),
        "=" | "+" => STEPS.iter().copied().find(|s| *s > z + 0.001).or(Some(z)),
        "-" => STEPS
            .iter()
            .rev()
            .copied()
            .find(|s| *s < z - 0.001)
            .or(Some(z)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
