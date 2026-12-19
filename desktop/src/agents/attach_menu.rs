//! The composer's `@` / `/` menu in the view: what it lists (the open agent's files, the other
//! agents, the skills), its keys, the pick, and the popup drawn above the reply card.

use std::{cell::Cell, path::Path, rc::Rc};

use gpui::{Context, Task};
use valerie_proto::{Agent, Status};

use super::attach::{self, MenuKind, Other, Pick, Popup};
use super::attachments::model::Draft;
use super::composer_view::{ComposerView, Submit};
use super::skills;
use crate::feed::feed;
use crate::picker::files;

/// Files the `@` menu ranks at most.
const MAX_FILES: usize = 20_000;

#[derive(Default)]
pub struct AtMenu {
    pub popup: Option<Popup>,
    /// Esc closed the menu of the token starting here: closed until that token goes.
    dismissed: Option<usize>,
    /// The text and caret the popup was built for.
    seen: Option<(String, usize)>,
    /// The open agent's folder the files are of.
    cwd: Option<String>,
    files: Vec<String>,
    others: Vec<Other>,
    skills: Vec<(String, String)>,
    /// The caret's window x when the token opened, and the card's left edge, as last painted.
    pub(super) token_x: Option<f32>,
    pub(super) card_x: Rc<Cell<f32>>,
    _walk: Option<Task<()>>,
}

fn other(a: &Agent) -> Other {
    let word = match a.status {
        Status::Idle => "idle",
        Status::Busy => "working",
        Status::Waiting => "asks",
    };
    Other {
        mention: format!("@{}", a.name.replace(char::is_whitespace, "-")),
        name: a.name.clone(),
        detail: format!("{} — {word}", a.host),
    }
}

impl ComposerView {
    /// The open agent's folder (its files, when on this machine) and the other agents.
    pub fn set_world(&mut self, cwd: Option<String>, others: &[Agent], cx: &mut Context<Self>) {
        let m = &mut self.menu;
        m.others = others.iter().map(other).collect();
        m.seen = None;
        if m.cwd == cwd && m._walk.is_some() {
            return;
        }
        m.cwd = cwd.clone();
        m.skills = skills::claude_skills(&skills::claude_dir(), cwd.as_deref().map(Path::new));
        m.files.clear();
        m.seen = None;
        let roots = files::roots(cwd);
        if roots.is_empty() {
            m._walk = None;
            return;
        }
        let (tx, rx) = futures::channel::mpsc::unbounded();
        files::walk(roots, Default::default(), tx);
        m._walk = Some(feed(rx, cx, Self::add_files));
    }

    fn add_files(&mut self, batch: Vec<crate::picker::item::Item>, cx: &mut Context<Self>) {
        let room = MAX_FILES.saturating_sub(self.menu.files.len());
        self.menu
            .files
            .extend(batch.into_iter().take(room).map(|i| i.label));
        self.menu.seen = None;
        cx.notify();
    }

    /// After any change: the menu for the token at the caret.
    pub(super) fn menu_sync(&mut self) {
        let enabled = self.enabled();
        let c = &self.composer;
        let now = (c.text.clone(), c.cursor);
        if self.menu.seen.as_ref() == Some(&now) {
            return;
        }
        let m = &mut self.menu;
        m.seen = Some(now);
        let tok = (enabled && c.preedit().is_empty()).then(|| attach::token_at(&c.text, c.cursor));
        let Some((kind, start, query)) = tok.flatten() else {
            m.popup = None;
            m.dismissed = None;
            return;
        };
        if m.dismissed == Some(start) {
            return;
        }
        let rows = match kind {
            MenuKind::Slash => attach::slash_rows(&query, &m.skills),
            MenuKind::At => attach::at_rows(&query, &m.files, &m.others),
        };
        let old = m
            .popup
            .take()
            .filter(|p| p.kind == kind && p.start == start);
        if old.is_none() {
            m.token_x = self.caret.get().map(|b| f32::from(b.origin.x));
        }
        let keep = old.and_then(|p| p.rows.get(p.sel).map(|r| r.name.clone()));
        let sel = keep
            .and_then(|n| rows.iter().position(|r| r.name == n))
            .unwrap_or(0);
        m.popup = Some(Popup {
            kind,
            start,
            rows,
            sel,
        });
    }

    /// Keys for an open menu, before the box takes them. True: taken.
    pub(super) fn menu_key(
        &mut self,
        key: &str,
        ctrl: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.menu.popup.as_mut().filter(|p| !p.rows.is_empty()) else {
            return false;
        };
        match (ctrl, key) {
            (false, "down") | (true, "n") => p.step(1),
            (false, "up") | (true, "p") => p.step(-1),
            (false, "tab") if p.kind == MenuKind::At && !shift => p.next_section(),
            (false, "tab") => {
                let pick = p.rows[p.sel].pick.clone();
                self.pick(pick, false, cx);
            }
            (false, "enter") if !shift => {
                let pick = p.rows[p.sel].pick.clone();
                self.pick(pick, true, cx);
            }
            (false, "escape") | (true, "c") | (true, "[") => {
                self.menu.dismissed = Some(p.start);
                self.menu.popup = None;
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// A row picked: Enter (`run`: a command goes at once) or Tab / a click.
    pub(super) fn pick(&mut self, pick: Pick, run: bool, cx: &mut Context<Self>) {
        let Some(p) = self.menu.popup.take() else {
            return;
        };
        let c = &mut self.composer;
        let with = match &pick {
            Pick::Run(_) if run => "".to_string(),
            Pick::Run(w) => format!("{w} "),
            Pick::Insert(t) => t.clone(),
        };
        let (text, cursor) = attach::replace(&c.text, p.start, c.cursor, &with);
        // the token gives way to the pick (restore would put the old draft after it)
        let (Pick::Run(wire), true) = (pick, run) else {
            (c.text, c.cursor) = (text, cursor);
            return;
        };
        // the command goes on its own; the draft's other words stay in the box
        if self.enabled() {
            let kept = Draft {
                typed: wire.clone(),
                items: Vec::new(),
            };
            cx.emit(Submit(wire, Vec::new(), kept));
        }
        self.composer.keep(&text);
    }
}
