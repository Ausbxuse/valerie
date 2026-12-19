//! The stage: where each column's sheet sits this frame (gliding while the strip moves), the
//! sheet drawn with its header.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use super::head::Look;
use super::minimap;
use super::strip::{ColId, Placed};
use super::view::{Shell, Slot};
use crate::theme::{Theme, size};

impl Shell {
    /// Aim the sheets and minimap at their new positions.
    pub(super) fn motion(&mut self, w: f32, h: f32, cx: &gpui::App) -> Vec<Placed> {
        let vp = w - 2.0 * size::STRIP_GAP();
        let mut placed = self.strip.place(vp, size::STRIP_GAP());
        let term = |p: &Placed| {
            self.sheets
                .iter()
                .any(|s| s.id == p.id && s.sheet.icon(cx) == "col-term")
        };
        if placed.first().is_some_and(term) {
            self.strip.centre_lone(&mut placed, vp, size::COLUMN_MAX());
        }
        let snap = self.stage_w != Some(w) || crate::motion::reduced();
        self.stage_w = Some(w);
        self.glide.aim(&placed, Some(self.was), snap, vp);
        self.was = self.strip.focused();
        let ring = minimap::run(&minimap::blocks(&placed, vp, h, self.was));
        self.glide.aim_ring(ring, snap);
        placed
    }

    pub(super) fn sheet(
        &self,
        p: &Placed,
        scale: f32,
        h: f32,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(Slot { sheet, head, .. }) = self.sheets.iter().find(|s| s.id == p.id) else {
            return div().into_any_element();
        };
        let gap = size::STRIP_GAP();
        let x = if self.snapshots.active() {
            super::glide::rest(p, self.stage_w.unwrap_or_default() - 2.0 * gap)
        } else {
            self.glide.x(p.id).unwrap_or(p.x)
        } + gap;
        // GPUI can translate cached text by whole device pixels only.
        let x = crate::term::glide::snapped(x, scale);
        if x + p.w < 0.0 || x > self.stage_w.unwrap_or(f32::MAX) {
            return div().into_any_element();
        }
        let id = p.id;
        let focused = self.strip.focused() == id;
        let agent = sheet.header(cx).agent;
        let report = &self.status.read(cx).report;
        let look = Look {
            focused,
            // The C-f prefix armed from this column (shell/prefix.rs): PRFX and its countdown.
            prefix: self.prefix.armed().filter(|_| focused),
            finding: focused && self.finding(),
            subs: agent.and_then(|a| report.meter(&a)?.subs.clone()),
        };
        // kept through the clock's pure ticks (a mark turning in the column), drawn again when
        // the shell's look of it or its words change
        head.update(cx, |h, cx| {
            if h.look != look {
                h.look = look;
                cx.notify();
            }
        });
        let header = gpui::AnyView::from(head.clone()).kept(crate::still::era());
        let body = div().flex_1().min_h_0().child(sheet.view());
        let edge = |f, lo| crate::views::model::edge(f, h, size::STRIP_GAP(), lo);
        let (top, foot) = (edge(p.y[0], true), edge(p.y[1], false));
        let pane = sheet_box(x, p.w, foot - top, theme)
            .top(px(size::SHEET_MARGIN() + top))
            .flex()
            .flex_col()
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                this.clicked(id, window, cx);
            }))
            .child(header)
            .child(body);
        #[cfg(feature = "live")]
        let pane = crate::live::mark(pane, move || format!("sheet-{id}"));
        pane.into_any_element()
    }

    /// A click in a column focuses it first (iter-864's `desk_click`); the column then takes the
    /// click itself. Without this the keyboard moved there and the strip's keys stayed behind.
    fn clicked(&mut self, id: ColId, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip.focused() != id {
            self.strip.focus(id);
            self.settle(window, cx);
        }
    }
}

/// A rounded sheet lifted off the backdrop, `x` from the stage's left edge. Under compositor glass
/// it casts no shadow, as iter-864's: through the see-through gap beside the rail the shadow read
/// as a darker band.
pub(super) fn sheet_box(x: f32, w: f32, h: f32, theme: &Theme) -> gpui::Div {
    let lift = crate::glass::shown(theme.dark) != crate::glass::Mode::Compositor;
    div()
        .absolute()
        .top(px(size::SHEET_MARGIN()))
        .left(px(x))
        .w(px(w))
        .h(px(h))
        .rounded(px(size::SHEET_RADIUS()))
        .bg(crate::glass::sheet_bg(
            theme.page,
            theme.backdrop,
            theme.dark,
        ))
        .when(lift, |d| d.shadow(crate::theme::shadows(&theme.lift)))
        .overflow_hidden()
}

impl Shell {
    /// The stage: the sheets where the motion puts them, the folder note.
    pub(super) fn stage_el(
        &mut self,
        stage_w: f32,
        sheet_h: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (gpui::Div, Vec<super::strip::Placed>) {
        let placed = self.motion(stage_w, sheet_h, cx);
        self.snapshots(&placed, stage_w, theme, window);
        self.animate(window, cx);
        let sheets: Vec<AnyElement> = placed
            .iter()
            .map(|p| self.sheet(p, window.scale_factor(), sheet_h, theme, cx))
            .collect();
        // Down to the window's foot, under the system bar: the sheets' lift falls there.
        let full = sheet_h + size::SHEET_MARGIN() + size::BAR_H();
        let stage = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .children(sheets)
            .children(self.empty_el(theme, window, cx))
            .children(self.folder_note.as_ref().map(|n| n.view(theme)))
            .child(self.wheel_canvas(cx));
        #[cfg(feature = "live")]
        let stage = crate::live::mark(stage, || "stage".into());
        let band = div().flex_1().h(px(full)).overflow_hidden().child(stage);
        (band, placed)
    }
}
