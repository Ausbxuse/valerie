//! A column's header as a view of its own: it reads the column's header words when drawn, so a
//! change of them (a program's run time, the git counts, the state capsule) redraws the header
//! alone, not the window; what the shell decides of it (focus, PRFX, FIND, the subagents meter)
//! is handed over as the shell draws.

use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Context, IntoElement, Render, Window, div};
use valerie_proto::status::Subs;

use super::bars;
use super::column::Header;
use crate::theme::Theme;

/// What the shell shows of a column: its header's words, icon, unsaved dot and prefix countdown.
#[derive(PartialEq)]
pub(super) struct Shown(pub Header, pub &'static str, pub bool, pub Option<Instant>);

/// What the shell decides of a header, as it last drew.
#[derive(Default, PartialEq)]
pub(super) struct Look {
    pub focused: bool,
    /// The C-f prefix armed from this column, since then.
    pub prefix: Option<Instant>,
    pub finding: bool,
    pub subs: Option<Subs>,
}

/// Reads the column's header words (none once the column is gone).
type Read = Rc<dyn Fn(&App) -> Option<Shown>>;

pub struct Head {
    read: Read,
    pub(super) look: Look,
}

impl Head {
    pub(super) fn new(read: impl Fn(&App) -> Option<Shown> + 'static) -> Self {
        Head {
            read: Rc::new(read),
            look: Look::default(),
        }
    }
}

impl Render for Head {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(Shown(mut head, icon, unsaved, mut armed)) = (self.read)(cx) else {
            return div().into_any_element();
        };
        let look = &self.look;
        if let Some(at) = look.prefix {
            (head.mode, armed) = ("PRFX", Some(at));
        }
        if look.finding {
            head.mode = "FIND";
        }
        if head.agent.is_some() {
            head.subs = look.subs.clone();
        }
        let theme = Theme::current(window);
        bars::header(&head, icon, unsaved, armed, look.focused, &theme).into_any_element()
    }
}
