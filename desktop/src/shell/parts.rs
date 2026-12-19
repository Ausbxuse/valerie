//! The rail and the system bar as views of their own, so a scroll's frames can keep them as last
//! drawn (`still`); each asks the shell for its elements when it is drawn.

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, StyleRefinement, Subscription,
    WeakEntity, Window, div, prelude::*, px, relative,
};

use super::host_tabs;
use super::minimap::Mini;
use super::view::Shell;
use crate::fonts;
use crate::status::{self, Status, fit};
use crate::theme::{Theme, size};

type Draw = fn(&mut Shell, &mut Window, &mut Context<Shell>) -> AnyElement;

pub struct Part {
    shell: WeakEntity<Shell>,
    draw: Draw,
    /// The rail needs the agent report alone. Machine readings update the bar.
    _status: Subscription,
}

impl Part {
    pub(super) fn new(
        draw: Draw,
        status: &Entity<Status>,
        readings: bool,
        cx: &mut Context<Shell>,
    ) -> Entity<Part> {
        let shell = cx.weak_entity();
        cx.new(|cx| Part {
            shell,
            draw,
            _status: if readings {
                cx.observe(status, |_, _, cx| cx.notify())
            } else {
                cx.subscribe(status, |_, _, _: &status::ReportChanged, cx| cx.notify())
            },
        })
    }
}

impl Render for Part {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draw = self.draw;
        let el = self.shell.update(cx, |shell, cx| draw(shell, window, cx));
        el.unwrap_or_else(|_| div().into_any_element())
    }
}

/// The rail's place: its width, the stage's height.
pub(super) fn rail_box() -> StyleRefinement {
    (StyleRefinement::default().flex_none())
        .w(px(size::RAIL_W()))
        .h_full()
}

/// The system bar's place.
pub(super) fn bar_box() -> StyleRefinement {
    (StyleRefinement::default().flex_none())
        .w(relative(1.0))
        .h(px(size::BAR_H()))
}

impl Shell {
    /// The left rail: the desks, then the tools at its foot.
    pub(super) fn rail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::current(window);
        let this = cx.entity().downgrade();
        let status = self.status.clone();
        let foot = size::BAR_H() + super::railtools::height() + size::SHEET_MARGIN();
        let room = window.viewport_size().height / px(1.0) - foot;
        let list_h = super::deskrail::list_h(room);
        let rail = self.desk_rail(&status.read(cx).report, this, list_h, window, cx);
        let pane = div()
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .child(rail)
            .child(div().flex_1())
            .child(self.rail_tools(&theme, cx));
        #[cfg(feature = "live")]
        let pane = crate::live::mark(pane, || "rail".into());
        pane.into_any_element()
    }

    /// The system bar under the stage: the hosts, the minimap, the machine's readings; a narrow
    /// one gives up what status/fit.rs says, in its order, so none of them overlap.
    pub(super) fn bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::current(window);
        let agents = self.agents.read(cx).state();
        let open = agents.open.as_ref();
        let here = self.sessions().swap_remove(self.desks.at());
        let tabs = self.host_tabs(Some(&here), cx);
        let bar_w = window.viewport_size().width / px(1.0);
        let medium = |text: &str, size: f32| fonts::sans_w(window, text, size, FontWeight::MEDIUM);
        let text: Vec<(f32, f32)> = (tabs.iter().enumerate())
            .map(|(i, t)| {
                let num = medium(&(i + 1).to_string(), size::HOST_TAB_NUM());
                (num, medium(&t.name, size::BAR_TEXT()))
            })
            .collect();
        let name = self.window_name(cx);
        let mini = Mini {
            name_w: medium(&name, size::BAR_TEXT()),
            name,
            row: self.mini_row(),
        };
        let status = self.status.read(cx);
        let wants = fit::wants(&agents.list, open, status);
        let room = fit::FitIn {
            bar_w,
            tabs_full: host_tabs::tabs_w(&text, true),
            tabs_short: host_tabs::tabs_w(&text, false),
            pill_min: mini.least_w(),
        };
        let c = fit::fit_compact(room, &wants);
        let vis = fit::fit_corner(&wants, room.budget(c));
        let right = self.corner(vis, c, &theme);
        let this = cx.entity().downgrade();
        let on_tab = move |n, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.go_session(n, window, cx));
        };
        let tabs = host_tabs::row(&tabs, c.tab_names, on_tab, &theme);
        let bar = self.system_bar((tabs, right), mini, bar_w, &theme, cx);
        #[cfg(feature = "live")]
        let bar = crate::live::mark(bar, || "bar".into());
        bar.into_any_element()
    }

    /// The bar's corner as a view of its own: while a reading eases to its next, the marks' clock
    /// draws the corner alone, not the whole bar (~1 ms a tick).
    fn corner(&self, vis: Vec<fit::Wid>, c: fit::Compact, theme: &Theme) -> gpui::Div {
        let (status, agents, theme) = (self.status.clone(), self.agents.clone(), theme.clone());
        let draw = move |_: &mut Window, cx: &mut App| {
            let (status, agents) = (status.read(cx), agents.read(cx).state());
            let open = agents.open.as_ref();
            let start = Instant::now();
            let corner = status::bar::right(&agents.list, open, status, (&vis, c, &theme));
            let moving = status.eased.moving(start);
            let clock = moving.then(|| crate::motion::mark_clock().absolute().size_0());
            corner.children(clock).into_any_element()
        };
        div()
            .flex()
            .flex_none()
            .child(crate::mover::live("corner", draw))
    }
}
