//! The agent column drawn: the thread over the composer's foot, the rail, the jump to the
//! bottom, the selection and a sent picture's lightbox over it all.

use gpui::{AnyElement, App, Context, Div, List, MouseButton, Window, div, list, prelude::*, px};

use super::AgentsView;
use crate::agents::attachments::lightbox::lightbox;
use crate::agents::scroll::to_bottom;
use crate::fonts;
use crate::theme::{Theme, size};

impl Render for AgentsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window).conversation();
        self.scale = window.scale_factor();
        if self.lightbox.is_some() {
            window.focus(&self.thread_focus, cx);
        }
        let lightbox = self.lightbox_el(&theme, window, cx);
        if std::mem::take(&mut self.focus_pane) {
            self.pane_focus(window, cx);
        }
        self.sel_frame();
        self.reveal_frame(window);
        self.glide_frame(window);
        let thread = self.thread_el(&theme, cx);
        let composer = self.foot(&theme, window, cx);
        let down = self.down_el(&theme, cx);
        div()
            .size_full()
            .relative()
            .text_color(theme.text)
            .font_family(fonts::SANS)
            .track_focus(&self.thread_focus)
            .on_key_down(cx.listener(Self::on_key))
            .child(self.thread_pane(thread, cx))
            .on_children_prepainted(self.rail_measure(cx))
            .when(self.state.awaiting && self.rows.is_empty(), |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(crate::agents::step_line::loader(&theme, size::STEP_H())),
                )
            })
            .children(self.rail_el(&theme, cx))
            .child(composer)
            .children(down)
            .children(self.select_el(&theme))
            .children(self.sel_listen(cx))
            .children(lightbox)
    }
}

impl AgentsView {
    /// The sent picture open over the window, closed by a click.
    fn lightbox_el(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.lightbox.as_ref().map(|route| {
            let me = cx.entity().downgrade();
            let close = move |_: &mut Window, cx: &mut gpui::App| {
                let _ = me.update(cx, |this, cx| {
                    this.lightbox = None;
                    cx.notify();
                });
            };
            lightbox(route, window.viewport_size(), self.scale, theme, close)
        })
    }

    /// The conversation's rows as a list, under the column's top gap; each row a view of its own,
    /// kept through the marks' ticks (`mover::keep`): a tick draws the moving row alone.
    fn thread_el(&self, theme: &Theme, cx: &mut Context<Self>) -> List {
        let view = cx.entity().downgrade();
        let theme = theme.clone();
        list(self.list.clone(), move |ix, _, _| {
            let (view, theme) = (view.clone(), theme.clone());
            let draw = move |_: &mut Window, cx: &mut App| {
                let row = view.update(cx, |this, cx| this.row(ix, &theme, cx));
                row.unwrap_or_else(|_| div().into_any_element())
            };
            crate::mover::keep(("row", ix), draw).into_any_element()
        })
        .size_full()
        .pt(px(size::THREAD_TOP()))
    }

    /// The button back to the end, while the thread is scrolled away from it.
    fn down_el(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        (!self.follow.0 && !self.rows.is_empty()).then(|| {
            to_bottom(
                theme,
                cx.listener(|this, _, _, cx| {
                    this.jump_bottom();
                    cx.notify();
                }),
            )
            .into_any_element()
        })
    }

    /// The thread's box: it stops at the composer's foot, so nothing shows between it and the bar.
    fn thread_pane(&self, thread: impl IntoElement, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom(px(size::COMPOSER_GAP_BELOW()))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::sel_down))
            .child(crate::agents::offscreen::width_probe())
            .child(self.wheel_glide(thread, cx))
    }
}
