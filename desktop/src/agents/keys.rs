//! The conversation's keys while the composer doesn't have them, vim-like: what each key
//! (or two-key sequence) asks for. A state machine without gpui; the view carries it out.

use std::time::{Duration, Instant};

use super::composer::EDIT_KEYS;
use crate::keys::local::{Group, Key, find, group, k, starts};

/// How far j/k scroll.
pub const LINE_PX: f32 = 22.0;
/// What Ctrl-f/b keep in view of the last screen.
pub const SCREEN_OVERLAP: f32 = 40.0;
/// How long the first Esc waits for the second, which stops the turn.
pub const ESC_STOP: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    None,
    /// Scroll by this many px (down is positive).
    Scroll(f32),
    /// Scroll by this share of the visible height.
    Page(f32),
    /// Scroll a screen less `SCREEN_OVERLAP` down (1.0) or up (-1.0).
    Screen(f32),
    Top,
    /// The bottom, following new rows again.
    Bottom,
    /// Give the composer the keyboard, caret at the draft's end.
    Compose,
    /// Send a draft that has words or cards, else `Compose`.
    Enter,
    /// Paste the clipboard into the draft after (`p`) or before (`P`) the caret.
    Put(bool),
    /// Drop the draft's cards (pictures, files, pasted text).
    ClearCards,
    /// Open or close the step under the pointer, else the last one.
    Toggle,
    OpenAll,
    CloseAll,
    /// Switch between compact and detailed steps (`zi`).
    Density,
    /// Open or close the background shells under the working line (`zb`).
    Shells,
    /// The first Esc while it works: one more stops it.
    Armed,
    Stop,
    /// Answer the question with the choice of this key.
    Choose(String),
    /// Move the marked choice by this many rows.
    Move(i32),
    /// Answer with the marked choice.
    Answer,
    /// Open (`zo`) or close (`zc`) the composer's tray.
    Tray(bool),
    /// Edit an earlier prompt (the hovered bubble, else the last) and go on from there.
    Edit,
    /// The review column for the last turn's changes.
    Review,
    /// The agents picker (go to anything narrowed to `@`).
    Agents,
    /// Your previous (`[p`, false) or next (`]p`, true) prompt.
    Prompt(bool),
    /// `:`: nvim's command line, as from every other column.
    Command,
    /// A leader sequence the conversation doesn't have (`<Space>ff`): nvim's, in its notation.
    Leader(String),
}

/// What the keys depend on besides themselves.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mode {
    /// It asks a question: digits, j/k and Enter answer it.
    pub asking: bool,
    /// Its turn runs: Esc Esc stops it.
    pub working: bool,
}

#[derive(Debug, Default)]
pub struct Keys {
    /// The first key of `gg` or `z…`.
    prefix: Option<char>,
    /// The leader keys typed so far (`space f`).
    leader: Option<String>,
    esc_at: Option<Instant>,
}

/// The thread's single keys (Esc's row stops only while a turn runs, and only twice in time).
const THREAD: &[Key<Act>] = &[
    k(&["j", "down"], Act::Scroll(LINE_PX), "Scroll down a line"),
    k(&["k", "up"], Act::Scroll(-LINE_PX), "Scroll up a line"),
    k(&["ctrl+d"], Act::Page(0.5), "Half a page down"),
    k(&["ctrl+u"], Act::Page(-0.5), "Half a page up"),
    k(&["ctrl+f"], Act::Screen(1.0), "A screen down"),
    k(&["ctrl+b"], Act::Screen(-1.0), "A screen up"),
    k(&["ctrl+e"], Act::Scroll(LINE_PX * 3.0), "Down a few lines"),
    k(&["ctrl+y"], Act::Scroll(-LINE_PX * 3.0), "Up a few lines"),
    k(&["pagedown"], Act::Page(1.0), "A page down"),
    k(&["pageup"], Act::Page(-1.0), "A page up"),
    k(&["G", "end"], Act::Bottom, "To the bottom"),
    k(&["home"], Act::Top, "To the top"),
    k(
        &["i", "a", "A", "o"],
        Act::Compose,
        "Reply (caret at the draft's end)",
    ),
    k(&["enter"], Act::Enter, "Send the draft, else reply"),
    k(
        &["p"],
        Act::Put(true),
        "Paste into the draft after the caret",
    ),
    k(
        &["P"],
        Act::Put(false),
        "Paste into the draft before the caret",
    ),
    k(&["X"], Act::ClearCards, "Clear the draft's cards"),
    k(&["e"], Act::Edit, "Edit a prompt and go on from there"),
    k(&["escape"], Act::Stop, "Stop the turn (twice)"),
    k(&["R"], Act::Review, "Review the turn's changes"),
    k(&[":"], Act::Command, "nvim's command line"),
];

/// The thread's two-key sequences, apart from `THREAD` so a named key like `up` never starts one.
const SEQS: &[Key<Act>] = &[
    k(&["gg"], Act::Top, "To the top"),
    k(&["za"], Act::Toggle, "Open or close the step"),
    k(&["zR"], Act::OpenAll, "Open every step"),
    k(&["zM"], Act::CloseAll, "Close every step"),
    k(&["zi"], Act::Density, "Detailed or compact steps"),
    k(&["zb"], Act::Shells, "Show or hide background shells"),
    k(&["zo"], Act::Tray(true), "Open the tray"),
    k(&["zc"], Act::Tray(false), "Close the tray"),
    k(&["[p"], Act::Prompt(false), "Your previous prompt"),
    k(&["]p"], Act::Prompt(true), "Your next prompt"),
];

/// The leader sequences: Space, then keys (iter-864's `<Space>fa`).
const LEADER: &[Key<Act>] = &[k(&["space f a"], Act::Agents, "Pick an agent")];

/// While it asks a question (digits are `choice`, they can't be a const row).
const QUESTION: &[Key<Act>] = &[
    k(&["j", "down"], Act::Move(1), "Next answer"),
    k(&["k", "up"], Act::Move(-1), "Previous answer"),
    k(&["enter"], Act::Answer, "Answer"),
];

/// The keys panel's groups for the conversation.
pub fn groups() -> Vec<Group> {
    let mut thread = group("Thread", THREAD);
    thread.1.extend(group("", SEQS).1);
    thread.1.extend(group("", LEADER).1);
    let mut question = group("Question", QUESTION);
    question.1.push(("1–9".into(), "Choose an answer"));
    let mut reply = group("Reply box", EDIT_KEYS);
    // Sent from composer_view.rs `on_key` (Enter takes Shift, Ctrl-v takes attachments).
    reply.1.extend([
        ("Enter".into(), "Send"),
        ("Shift-Enter".into(), "New line"),
        ("Esc".into(), "Leave the reply box"),
        ("Ctrl-v".into(), "Paste"),
    ]);
    vec![thread, question, reply]
}

impl Keys {
    /// `key` is a named key ("escape", "enter", "down"…) or the typed character ("G").
    pub fn key(&mut self, key: &str, ctrl: bool, mode: Mode, now: Instant) -> Act {
        if let Some(act) = self.lead(key, ctrl) {
            return act;
        }
        let prefix = self.prefix.take();
        if key != "escape" {
            self.esc_at = None;
        }
        if ctrl {
            return find(THREAD, &format!("ctrl+{key}")).unwrap_or(Act::None);
        }
        if let Some(p) = prefix {
            if let Some(act) = find(SEQS, &format!("{p}{key}")) {
                return act;
            }
            if key == "escape" {
                return Act::None;
            }
        }
        if mode.asking
            && let Some(act) = find(QUESTION, key).or_else(|| choice(key))
        {
            return act;
        }
        if starts(SEQS, key) {
            self.prefix = key.chars().next();
            return Act::None;
        }
        match find(THREAD, key) {
            Some(Act::Stop) if mode.working => self.escape(now),
            Some(Act::Stop) | None => Act::None,
            Some(act) => act,
        }
    }

    /// Whether a leader sequence is under way (its keys aren't the thread's).
    pub fn leading(&self) -> bool {
        self.leader.is_some()
    }

    /// `key` within a leader sequence (Space starts one): its act once whole, else nothing.
    fn lead(&mut self, key: &str, ctrl: bool) -> Option<Act> {
        let key = if key == " " { "space" } else { key };
        let seq = match self.leader.take() {
            Some(_) if ctrl || key == "escape" => return Some(Act::None),
            Some(seq) => format!("{seq} {key}"),
            None if key == "space" && !ctrl => key.to_owned(),
            None => return None,
        };
        if let Some(act) = find(LEADER, &seq) {
            return Some(act);
        }
        let more = |k: &&str| k.starts_with(&format!("{seq} "));
        if seq == "space" || LEADER.iter().any(|r| r.keys.iter().any(more)) {
            self.leader = Some(seq);
            return Some(Act::None);
        }
        // the rest of the user's leader maps run in nvim, as from the editor (iter-864)
        let keys: String = seq.split(' ').map(nvim_key).collect();
        Some(Act::Leader(keys))
    }

    fn escape(&mut self, now: Instant) -> Act {
        match self.esc_at.take() {
            Some(at) if now.duration_since(at) < ESC_STOP => Act::Stop,
            _ => {
                self.esc_at = Some(now);
                Act::Armed
            }
        }
    }
}

/// A key's name as nvim's notation (`space` `<Space>`, `<` `<lt>`, `enter` `<Enter>`).
fn nvim_key(key: &str) -> String {
    match key {
        "space" => "<Space>".into(),
        "<" => "<lt>".into(),
        k if k.chars().count() == 1 => k.into(),
        k => format!("<{k}>"),
    }
}

/// A digit 1–9 chooses that answer.
fn choice(key: &str) -> Option<Act> {
    let digit = key.len() == 1 && matches!(key.as_bytes()[0], b'1'..=b'9');
    digit.then(|| Act::Choose(key.into()))
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
