//! What a feature gives the shell to be a column of the strip: a gpui view that takes the
//! keyboard, and the words of its header (mode, where, state).

use gpui::{
    AnyView, App, AppContext, Context, Entity, EntityId, FocusHandle, Focusable, Render,
    StyleRefinement, Styled, Subscription, Window,
};

use super::head::{Head, Shown};
use super::strip::ColId;
use super::view::{Shell, Slot};
use crate::shim::host::TermHost;

/// A column's header line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    /// The mode word ("NORM", "TERM", "INSR").
    pub mode: &'static str,
    /// Where it works: a path (shown from `~`) or a URL.
    pub place: String,
    /// Plain capsules before the state's (an editor's line:col and language).
    pub caps: Vec<String>,
    /// The state capsule at the right end.
    pub state: Option<State>,
    /// The folder's repository: its branch and change counts.
    pub git: Option<crate::git::status::GitStatus>,
    /// Words after the repository's: a recording macro, pending keys, nvim's message.
    pub notes: Vec<State>,
    /// The file's errors and warnings, before the plain capsules.
    pub tally: [usize; 2],
    /// The agent the column shows: the shell puts its running subagents in `subs`.
    pub agent: Option<valerie_proto::AgentId>,
    /// Its running subagents (from the status report), the meter before the state's capsule.
    pub subs: Option<valerie_proto::status::Subs>,
}

/// The capsule's words and tint.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub text: String,
    pub tint: Tint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Plain,
    Work,
    Asks,
    /// An error (an editor's failed command).
    Fail,
    /// Words without a capsule: quiet, faint, in the accent (a recording macro), or an error's.
    Quiet,
    Faint,
    Accent,
    Error,
    Warning,
}

/// A feature's view that can be a column.
pub trait Column: Render + Focusable {
    fn header(&self, cx: &App) -> Header;
    /// The Lucide icon leading its header (none: the mode word leads).
    fn icon(&self, _cx: &App) -> &'static str {
        ""
    }
    /// Its last `n` lines as text, for the overview's card (none: the card shows its name).
    fn preview(&self, _n: usize, _cx: &App) -> Vec<String> {
        Vec::new()
    }
    /// The file it shows holds unsaved edits (iter-864's green dot after the name).
    fn unsaved(&self, _cx: &App) -> bool {
        false
    }
    /// When its C-f prefix was armed, while it is (a countdown under PRFX).
    fn armed(&self, _cx: &App) -> Option<std::time::Instant> {
        None
    }
    /// What the shell draws of it besides its header, as a fingerprint (the agent column: the
    /// agents the rail, the bar and the desks follow), none when nothing: a change of it draws
    /// the window afresh. Any other change of the column (a new transcript line, a terminal's
    /// line) redraws the column alone, or its header (`Head`) when its words changed; only a new
    /// folder or icon (the rail and the overview name it by them) reaches the shell too.
    fn follows(&self, _cx: &App) -> Option<u64> {
        None
    }
}

fn shown<T: Column>(col: &T, cx: &App) -> Shown {
    Shown(col.header(cx), col.icon(cx), col.unsaved(cx), col.armed(cx))
}

/// A column as the shell holds it, whatever its feature.
pub trait Sheet {
    fn view(&self) -> AnyView;
    fn id(&self) -> EntityId;
    fn focus(&self, cx: &App) -> FocusHandle;
    fn header(&self, cx: &App) -> Header;
    fn icon(&self, cx: &App) -> &'static str;
    fn preview(&self, n: usize, cx: &App) -> Vec<String>;
    /// Its header's view, and the window or the header redrawn as the column changes.
    fn observe(&self, cx: &mut Context<Shell>) -> (Subscription, Entity<Head>);
}

impl<T: Column> Sheet for Entity<T> {
    fn view(&self) -> AnyView {
        let full = StyleRefinement::default().size_full();
        crate::still::view(self.clone(), full)
    }

    fn id(&self) -> EntityId {
        self.entity_id()
    }

    fn focus(&self, cx: &App) -> FocusHandle {
        self.read(cx).focus_handle(cx)
    }

    fn header(&self, cx: &App) -> Header {
        self.read(cx).header(cx)
    }

    fn icon(&self, cx: &App) -> &'static str {
        self.read(cx).icon(cx)
    }

    fn preview(&self, n: usize, cx: &App) -> Vec<String> {
        self.read(cx).preview(n, cx)
    }

    fn observe(&self, cx: &mut Context<Shell>) -> (Subscription, Entity<Head>) {
        let col = self.downgrade();
        let head = cx.new(|_| Head::new(move |cx| col.upgrade().map(|c| shown(c.read(cx), cx))));
        let (mut was, mut followed, at) = (None, None, head.downgrade());
        let sub = cx.observe(self, move |shell, col, cx| {
            let col = col.read(cx);
            // Compare the settled header to the one actually drawn before scrolling.
            let follows = col.follows(cx);
            if follows.is_some() && crate::still::hold() {
                return;
            }
            let now = shown(col, cx);
            let named = |w: &Shown| w.0.place == now.0.place && w.1 == now.1;
            let (same, same_name) = (was.as_ref() == Some(&now), was.as_ref().is_some_and(named));
            was = Some(now);
            // a terminal's new line redraws the terminal alone (gpui draws what was notified),
            // its run time its header alone; the overview over the window shows every column
            if follows.is_some() {
                shell.session_changed(cx);
            }
            let moved = std::mem::replace(&mut followed, follows) != follows;
            if moved || shell.overlay.is_some() || !same_name {
                crate::asks::note(std::any::type_name::<T>());
                shell.changed(cx);
            } else if !same {
                let _ = at.update(cx, |_, cx| cx.notify());
            }
        });
        (sub, head)
    }
}

impl Shell {
    /// A feature's column, right of the focused one, `share` of the window wide; focused. `subs`
    /// live as long as the column.
    pub fn open(
        &mut self,
        sheet: Box<dyn Sheet>,
        share: f32,
        mut subs: Vec<Subscription>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> ColId {
        let id = self.strip.open(share);
        let (observe, head) = sheet.observe(cx);
        subs.push(observe);
        self.sheets.push(Slot {
            id,
            sheet,
            head,
            _subs: subs,
        });
        self.settle(w, cx);
        id
    }

    /// Closes the column showing this view (a terminal whose session ended).
    pub(super) fn close_view(
        &mut self,
        view: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(slot) = self.sheets.iter().find(|s| s.sheet.id() == view) {
            self.strip.close(slot.id);
            self.settle(window, cx);
        }
    }

    /// A column's sheet noticed a change.
    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        self.adopt_agents(cx);
        self.follow_tmux(cx);
        self.again = true;
        self.session_changed(cx);
        cx.notify();
    }

    /// Every column's header, in the strip's order.
    pub(super) fn headers(&self, cx: &App) -> Vec<(ColId, Header)> {
        let header = |id| self.sheets.iter().find(|s| s.id == id);
        let ids = self.strip.ids();
        ids.filter_map(|id| header(id).map(|s| (id, s.sheet.header(cx))))
            .collect()
    }

    /// After the strip changed: drops closed columns' views and gives the focused one the keys.
    pub(super) fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<ColId> = self.strip.ids().collect();
        self.end_closed_terms(&ids, cx);
        self.sheets.retain(|s| ids.contains(&s.id));
        self.terms.retain(|(id, _)| ids.contains(id));
        self.todo = self.todo.filter(|id| ids.contains(id));
        self.editor = self.editor.take().filter(|(id, _)| ids.contains(id));
        self.viewer = self.viewer.take().filter(|(id, ..)| ids.contains(id));
        self.session_changed(cx);
        let focused = self.strip.focused();
        if let Some(slot) = self.sheets.iter().find(|s| s.id == focused) {
            window.focus(&slot.sheet.focus(cx), cx);
        }
        cx.notify();
    }

    /// Terminal columns no longer in the strip were closed: each one's own shell ends (iter-864
    /// `kill-pane`), through the column's own link, never by name.
    fn end_closed_terms(&self, ids: &[ColId], cx: &mut App) {
        for (id, _) in self.terms.iter().filter(|(id, _)| !ids.contains(id)) {
            let slot = self.sheets.iter().find(|s| s.id == *id);
            let view = slot.and_then(|s| s.sheet.view().downcast::<TermHost>().ok());
            if let Some(view) = view {
                let term = view.read(cx).term().clone();
                term.update(cx, |t, _| t.end_shell());
            }
        }
    }
}
