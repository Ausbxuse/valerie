//! A views key on the shell: the strip's views change and the chooser shows over the stage until
//! Alt is let go or another key is pressed.

use gpui::{AppContext, Context, ModifiersChangedEvent, Window};

use super::keymap::Action;
use super::overlay::Overlay;
use super::view::Shell;
use crate::theme::size;
use crate::views::chooser::{self, Chooser};
use crate::views::model::Views;

impl Shell {
    /// `Alt-[` / `Alt-]` / `Alt-\` / `Ctrl-Alt-1..4`: applied, then the chooser shows it.
    pub(super) fn views_key(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.strip.apply(action);
        let w = window.viewport_size().width / gpui::px(1.0) - size::RAIL_W();
        let (gap, v) = (size::STRIP_GAP(), &self.strip.views);
        let cols = self.strip.ids().count();
        let cap = Views::cap(w - 2.0 * gap, gap);
        let spec = chooser::spec(v, cap, v.effective(cols, w - 2.0 * gap, gap));
        match &self.overlay {
            Some(Overlay::Views { view }) => view.update(cx, |c, _| c.spec = spec),
            _ => {
                let view = cx.new(|_| Chooser { spec });
                self.overlay = Some(Overlay::Views { view });
            }
        }
        self.settle(window, cx);
    }

    /// Any other key closes the chooser, and the key does what it does.
    pub(super) fn chooser_off(&mut self, action: Action) {
        let open = matches!(self.overlay, Some(Overlay::Views { .. }));
        if open && !matches!(action, Action::Views(_)) {
            self.overlay = None;
        }
    }

    /// Letting go of Alt closes the chooser.
    pub(super) fn chooser_mods(
        &mut self,
        ev: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !ev.modifiers.alt && matches!(self.overlay, Some(Overlay::Views { .. })) {
            self.overlay = None;
            cx.notify();
        }
    }
}
