//! The grid's scrollbar drawn and under the mouse (iter-864's zed-editor bar): a faint track at each window's right edge (the column's right margin for the rightmost), the thumb for the shown page, a line at the cursor, the changes on its left half and the warnings on its right; the pointer on the track brightens the thumb, dragging it sets nvim's topline (the cursor kept on screen), a press on a tick goes to its line, on bare track centres the thumb there and keeps dragging. Nothing animates: an idle editor draws no frames.

use gpui::{
    AnyElement, Context, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Window, canvas, div, prelude::*, px,
};

use super::bar::{Hit, INSET, Scroll, Tick, ticks};
use super::decor::HunkKind;
use super::view::EditorView;
use crate::theme::decor::Pal;
use crate::theme::{Theme, size as sz};

/// The thumb held: (grid, press y on the track, topline - 1 at the press).
#[derive(Clone, Copy, Default)]
pub struct Drag(pub Option<(u64, f32, f32)>);

/// The topline, with the cursor kept on screen (else nvim scrolls back to it).
const TOPLINE_LUA: &str = r#"local win, top = ...
if not vim.api.nvim_win_is_valid(win) then return end
vim.api.nvim_win_call(win, function()
  local last = vim.api.nvim_buf_line_count(0)
  top = math.max(1, math.min(top, last))
  local h = vim.api.nvim_win_get_height(win)
  local so = math.min(vim.wo.scrolloff, math.floor((h - 1) / 2))
  local lo, hi = top + so, math.max(top + so, top + h - 1 - so)
  local cur = vim.fn.line(".")
  local lnum = math.min(math.max(cur, lo), hi, last)
  local view = { topline = top }
  if lnum ~= cur then view.lnum = lnum; view.col = 0; view.curswant = 0 end
  vim.fn.winrestview(view)
end)"#;

/// The cursor to a line of the window, its line in the middle.
const LINE_LUA: &str = r#"local win, line = ...
if not vim.api.nvim_win_is_valid(win) then return end
vim.api.nvim_win_call(win, function()
  vim.cmd("normal! m'")
  vim.api.nvim_win_set_cursor(win, { math.min(line, vim.api.nvim_buf_line_count(0)), 0 })
  vim.cmd("normal! ^zz")
end)"#;

/// One window's track: its grid, nvim's window, where it sits on the grid (px) and its geometry.
struct Track {
    grid: u64,
    win: i64,
    top: f32,
    left: Option<f32>,
    sc: Scroll,
    ticks: Vec<(i64, i64, Tick)>,
}

/// A change on the track's left half, a warning on its right.
fn tick_el(sc: &Scroll, t: (i64, i64, Tick), w: f32, theme: &Theme) -> gpui::Div {
    let (pal, (top, h)) = (Pal::of(theme), sc.tick(t));
    let half = (w - 5.0) / 2.0;
    let (x, color) = match t.2 {
        Tick::Git(HunkKind::Add) => (0.0, pal.add),
        Tick::Git(HunkKind::Change) => (0.0, pal.change),
        Tick::Git(HunkKind::Delete) => (0.0, pal.del),
        Tick::Diag(1) => (half, pal.err),
        Tick::Diag(_) => (half, pal.warn),
    };
    let at = div().absolute().top(px(top)).left(px(2.0 + x));
    at.w(px(half)).h(px(h)).rounded(px(1.0)).bg(color)
}

impl EditorView {
    fn tracks(&self) -> Vec<Track> {
        let width = self.screen.grid.width as i64;
        let whole = self.native().then_some(self.page_h).filter(|h| *h > 0.0);
        let shown = self.screen.wins.places.iter();
        let shown = shown.filter(|(_, p)| !p.hidden && p.float.is_none() && p.height > 0);
        let track = |(g, p): (&u64, &super::windows::Place)| {
            let v = self.screen.views.0.get(g)?;
            let right = p.col + p.width as i64;
            let d = &self.notes.decor;
            let rows = p.height as f32 * sz::EDIT_LINE();
            // the only window's track is the whole page, its paddings too
            let (top, eh) = match whole {
                Some(h) => (-sz::EDIT_PAD_Y(), h),
                None => (p.row as f32 * sz::EDIT_LINE(), rows),
            };
            Some(Track {
                grid: *g,
                win: v.win,
                top,
                left: (right < width).then_some(right as f32 * self.cell_w),
                sc: Scroll::new(v, p.height, eh),
                ticks: if d.win == v.win { ticks(d) } else { Vec::new() },
            })
        };
        shown.filter_map(track).collect()
    }

    /// The tracks over the grid, and while the thumb is held the pointer's moves and release.
    pub(super) fn bars(&self, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = self
            .tracks()
            .into_iter()
            .map(|t| self.bar(t, theme, cx))
            .collect();
        if self.drag.0.is_some() {
            out.push(self.drag_listen(cx));
        }
        out
    }

    fn bar(&self, t: Track, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (ty, th) = t.sc.thumb();
        let held = self.drag.0.is_some_and(|d| d.0 == t.grid);
        let (base, w) = match t.left {
            Some(x) => (div().left(px(sz::EDIT_PAD_X() + x)), self.cell_w),
            None => (div().right_0(), sz::EDIT_BAR_W()),
        };
        let group: gpui::SharedString = format!("bar{}", t.grid).into();
        let tint = |a: f32| theme.text.opacity(a);
        let thumb = div()
            .absolute()
            .top(px(ty))
            .left(px(INSET))
            .w(px(w - 2.0 * INSET))
            .h(px(th))
            .rounded(px(4.0))
            .bg(tint(if held { 0.21 } else { 0.09 }))
            .group_hover(group.clone(), |s| {
                s.bg(tint(if held { 0.21 } else { 0.15 }))
            });
        let mark = div()
            .absolute()
            .top(px(t.sc.cursor_y()))
            .left(px(2.0))
            .w(px(w - 5.0))
            .h(px(1.5))
            .bg(theme.text_3.opacity(0.7));
        let ticks = t.ticks.iter().map(|&k| tick_el(&t.sc, k, w, theme));
        let ticks: Vec<_> = ticks.collect();
        let (top, held) = (t.top, t);
        base.absolute()
            .group(group)
            .top(px(sz::EDIT_PAD_Y() + top))
            .w(px(w))
            .h(px(held.sc.height()))
            .bg(tint(0.035))
            .child(thumb)
            .children(ticks)
            .child(mark)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                    let y = f32::from(ev.position.y - v.origin.get().y) - top;
                    v.bar_press(&held, y, cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    fn bar_press(&mut self, t: &Track, y: f32, cx: &mut Context<Self>) {
        match t.sc.hit(y, &t.ticks) {
            Hit::Thumb => self.drag.0 = Some((t.grid, y, t.sc.top)),
            Hit::Track(top) => {
                self.drag.0 = Some((t.grid, y, (top - 1) as f32));
                self.topline(t.win, top);
            }
            Hit::Tick(line) => {
                if let Some(s) = &self.session {
                    s.nvim.lua(LINE_LUA, vec![t.win.into(), line.into()]);
                }
            }
        }
        cx.notify();
    }

    fn topline(&self, win: i64, top: i64) {
        if let Some(s) = &self.session {
            s.nvim.lua(TOPLINE_LUA, vec![win.into(), top.into()]);
        }
    }

    fn drag_listen(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        let listen = move |_, _, window: &mut Window, _: &mut gpui::App| {
            let v = view.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    let _ = v.update(cx, |this, cx| this.bar_move(ev, cx));
                }
            });
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                    let _ = view.update(cx, |this, cx| {
                        this.drag.0 = None;
                        cx.notify();
                    });
                }
            });
        };
        canvas(|_, _, _| {}, listen)
            .absolute()
            .size_0()
            .into_any_element()
    }

    fn bar_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((grid, y0, top0)) = self.drag.0 else {
            return;
        };
        if ev.pressed_button != Some(MouseButton::Left) {
            self.drag.0 = None;
            return cx.notify();
        }
        let Some(t) = self.tracks().into_iter().find(|t| t.grid == grid) else {
            return;
        };
        let y = f32::from(ev.position.y - self.origin.get().y) - t.top;
        let top = t.sc.drag_top(top0, y - y0);
        if t.sc.top as i64 + 1 != top {
            self.topline(t.win, top);
        }
    }
}
