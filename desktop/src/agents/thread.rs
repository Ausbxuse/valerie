//! The thread's rows: rebuilt from the conversation (splicing only the tail that changed),
//! steps and folds opened and shut, and one row drawn in the centred reading column.

use std::time::SystemTime;

use gpui::{AnyElement, Context, IntoElement, div, prelude::*, px};

use super::rows;
use super::steps::{Body, Row};
use super::view::AgentsView;
use crate::theme::{Theme, size};

impl AgentsView {
    /// Rebuilds the rows and tells the list which tail of them changed.
    pub(super) fn refresh(&mut self) {
        let rows = super::tail::thread(&self.state, SystemTime::now());
        let mut rows = self.density.apply(rows, &mut self.opened);
        super::shell_out::show(&mut rows, self.outputs.ends());
        let same = self
            .rows
            .iter()
            .zip(&rows)
            .take_while(|(a, b)| a == b)
            .count();
        // The list's last item is the space the composer covers. A thread new from its first
        // row (another agent, a reset) opens at its end.
        if same == 0 {
            self.list.reset(rows.len() + 1);
            if self.follow.0 {
                self.list.set_follow_mode(gpui::FollowMode::Tail);
            }
        } else {
            self.list
                .splice(same..self.rows.len() + 1, rows.len() - same + 1);
        }
        self.rows = rows;
        // Preview indices belong to the shortened list, not to the saved conversation.
        if !self.state.awaiting || !self.state.messages.is_empty() {
            self.land_back();
        }
    }

    pub(super) fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        let open = !self.opened.remove(key);
        if open {
            self.opened.insert(key.to_owned());
        }
        self.reveal.toggle(key, open);
        self.remeasure(key);
        self.sync_outputs(cx);
        cx.notify();
    }

    /// The list measures the row that holds `key` again.
    fn remeasure(&mut self, key: &str) {
        let holds = |row: &Row| match &row.body {
            Body::Group { steps, .. } => row.key == key || steps.iter().any(|s| s.key == key),
            _ => row.key == key || key.starts_with(&format!("{}#chip", row.key)),
        };
        if let Some(at) = self.rows.iter().position(holds) {
            self.list.splice(at..at + 1, 1);
        }
    }

    /// Moves opening and shutting bodies a frame on, their rows measured again, and asks for
    /// the next frame while any moves.
    pub(super) fn reveal_frame(&mut self, window: &mut gpui::Window) {
        let moving = self.reveal.step(std::time::Instant::now());
        for key in &moving {
            self.remeasure(key);
        }
        if !moving.is_empty() {
            crate::asks::frame(window, "thread");
        }
    }

    /// The composer over the column's foot, measured as laid out: a taller composer (tray open,
    /// two rows) pushes the thread's end up instead of covering it.
    pub(super) fn composer_el(&self, cx: &mut Context<Self>) -> gpui::Div {
        let measured = self.composer_h.clone();
        let height = |b: &gpui::Bounds<gpui::Pixels>| f32::from(b.size.height);
        // kept through the marks' ticks, as the rows are (`mover::keep`)
        let composer = gpui::AnyView::from(self.composer.clone()).kept(crate::still::era());
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .child(column(composer))
            // A taller composer (tray open, two rows) pushes the thread's end up, not over it.
            .on_children_prepainted(measure(cx, measured, height, |this, cx| {
                let end = this.rows.len();
                this.list.splice(end..end + 1, 1);
                cx.notify();
            }))
    }

    pub(super) fn row(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(ix) else {
            // The composer's measured height (tray, rows) over the thread's foot (which stops
            // at the composer's own), plus the gap above it.
            let over = self.composer_h.get() - size::COMPOSER_GAP_BELOW();
            let under = over + size::THREAD_UNDER_COMPOSER();
            return div().h(px(under)).into_any_element();
        };
        let prev = ix.checked_sub(1).and_then(|i| self.rows.get(i));
        let ctx = self.row_ctx(theme, cx);
        let sel = self.selected(ix).then_some(theme.sel);
        let row_sel = self.row_sel(ix);
        let el = column(rows::render(row, prev, &ctx, &row_sel)).bg(sel.unwrap_or_default());
        // its place painted ahead of its texts' (the mouse selection's hit test)
        let el = div()
            .relative()
            .child(super::prose_text::row_mark(&row_sel))
            .child(el);
        match &self.select.yanked {
            Some((key, n)) if *key == row.key => super::yank_flash::wash(el, *n, theme.sel),
            _ => el.into_any_element(),
        }
    }
}

/// A first child's length (`read` from its bounds) kept in `cell` as laid out; `changed` runs
/// on the view the next moment it differs.
pub(super) fn measure(
    cx: &mut Context<AgentsView>,
    cell: std::rc::Rc<std::cell::Cell<f32>>,
    read: fn(&gpui::Bounds<gpui::Pixels>) -> f32,
    changed: fn(&mut AgentsView, &mut Context<AgentsView>),
) -> impl Fn(Vec<gpui::Bounds<gpui::Pixels>>, &mut gpui::Window, &mut gpui::App) + 'static {
    let me = cx.entity().downgrade();
    move |bounds, _, cx| {
        let Some(v) = bounds.first().map(read) else {
            return;
        };
        if (v - cell.get()).abs() > 0.5 {
            cell.set(v);
            let me = me.clone();
            cx.defer(move |cx| {
                let _ = me.update(cx, changed);
            });
        }
    }
}

/// The reading column: at most 614 px, centred.
pub fn column(child: impl IntoElement) -> gpui::Div {
    let inner = div()
        .w_full()
        .max_w(px(size::COLUMN_MAX() + 2. * size::COLUMN_GUTTER()))
        .px(px(size::COLUMN_GUTTER()))
        .child(child);
    div().w_full().flex().justify_center().child(inner)
}
