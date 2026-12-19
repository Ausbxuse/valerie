//! The rail's foot tools (iter-864 ui/rail.rs): the todo column (`Alt-c`), the agent (focus its
//! column), go to anything (`Alt-p`) and the settings (`Ctrl-,`), bottom up from the rail's
//! foot, the last level with the sheets' bottoms (iter-864's foot 0); a tool for the place shown
//! is lit.

use gpui::{Div, MouseButton, SharedString, WeakEntity, div, prelude::*, px};

use super::strip::AGENT;
use super::view::Shell;
use crate::icons;
use crate::picker::view::Mode;
use crate::theme::{Theme, size};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Todo,
    Agent,
    Find,
    Settings,
}

const ALL: [Tool; 4] = [Tool::Todo, Tool::Agent, Tool::Find, Tool::Settings];

impl Tool {
    fn icon(self) -> &'static str {
        match self {
            Tool::Todo => "square-check",
            Tool::Agent => "rail-chat",
            Tool::Find => "rail-search",
            Tool::Settings => "rail-gear",
        }
    }
}

/// The tools' height at the rail's foot.
pub(super) fn height() -> f32 {
    let n = ALL.len() as f32;
    n * size::RAIL_TOOL() + (n - 1.0) * size::RAIL_TOOL_GAP()
}

impl Shell {
    /// The tools, for the foot of the rail.
    pub(super) fn rail_tools(&self, theme: &Theme, cx: &gpui::Context<Self>) -> Div {
        let focused = self.strip.focused();
        let lit = |t: Tool| match t {
            Tool::Todo => self.todo == Some(focused),
            Tool::Agent => focused == AGENT && self.strip.ids().any(|id| id == AGENT),
            Tool::Find | Tool::Settings => false,
        };
        let me = cx.entity().downgrade();
        let tools = ALL.map(|t| tool(t, lit(t), me.clone(), theme));
        div()
            .flex_none()
            .pl(px(size::TILE_X() + (size::TILE() - size::RAIL_TOOL()) / 2.0))
            .flex()
            .flex_col()
            .gap(px(size::RAIL_TOOL_GAP()))
            .children(tools)
    }

    fn rail_click(&mut self, t: Tool, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        match t {
            Tool::Todo => self.toggle_todo(window, cx),
            Tool::Agent => {
                self.strip.focus(AGENT);
                self.settle(window, cx);
            }
            Tool::Find => self.open_picker(Mode::Anything, window, cx),
            Tool::Settings => self.open_settings(window, cx),
        }
    }
}

fn tool(t: Tool, on: bool, me: WeakEntity<Shell>, theme: &Theme) -> gpui::Stateful<Div> {
    let hover = theme.hover;
    let ink = if on { theme.text } else { theme.text_3 };
    div()
        .id(SharedString::from(t.icon()))
        .size(px(size::RAIL_TOOL()))
        .rounded(px(size::TILE_RADIUS()))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |d| d.bg(hover))
        .when(!on, |d| d.hover(move |d| d.bg(hover)))
        .child(
            icons::icon(t.icon())
                .size(px(size::RAIL_TOOL_ICON()))
                .text_color(ink),
        )
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            let _ = me.update(cx, |this, cx| this.rail_click(t, window, cx));
        })
}
