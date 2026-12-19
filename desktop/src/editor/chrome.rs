//! nvim's chrome drawn natively over the column's page: the command line on a card near the page's foot (cmdband.rs), a message of several lines on a sheet there, and the completion menu hung under the cursor cell (or above the command line), nvim's own or blink.cmp's (cmp_place.rs); one-line messages, pending keys and a recording macro are words of the column's header (`words`).

use gpui::{AnyElement, Bounds, Context, Div, FontWeight, Hsla, Pixels, div, prelude::*, px};

use super::cmdband::Band;
use super::cmp_el::Anchor;
use super::ext::{Ext, Menu, Message};
use super::redraw::Screen;
use crate::fonts;
use crate::shell::column::{State, Tint};
use crate::theme::{Theme, size as sz};

/// The menu shows at most this many rows (iter-864's 'pumheight').
const MENU_ROWS: usize = 10;
/// A message sheet shows at most this many lines.
const SHEET_LINES: usize = 12;

/// Where the text starts across the page and its margin at the right, the page's height, and a
/// rendered note's caret on it (page px).
pub type Place = (f32, f32, f32, Option<Bounds<Pixels>>);

/// The chrome's layers, to lay over the page; empty when nvim
/// shows none of it.
pub fn layers(screen: &Screen, theme: &Theme, cell_w: f32, place: Place) -> Vec<AnyElement> {
    let (left, right, page_h, caret) = place;
    let ext = &screen.ext;
    let band = Band::over(screen, (left, right), page_h, cell_w);
    let mut out = completion(screen, theme, (cell_w, left, caret), &band);
    if let Some(c) = &ext.cmdline {
        out.push(band.draw(c, theme));
    }
    if let Some(m) = ext
        .message
        .as_ref()
        .filter(|m| ext.cmdline.is_none() && !m.in_header())
    {
        out.push(sheet(m, theme));
    }
    if let Some(m) = &ext.menu {
        out.push(menu(m, theme, (cell_w, left), &band));
    }
    out
}

/// blink's floats: at the keyword's and the cursor's cells in the grid, or above the command line.
fn completion(
    screen: &Screen,
    theme: &Theme,
    (cell_w, left, caret): (f32, f32, Option<Bounds<Pixels>>),
    band: &Band,
) -> Vec<AnyElement> {
    let (ext, grid) = (&screen.ext, &screen.grid);
    let room = (
        0.0,
        left + grid.width as f32 * cell_w + sz::EDIT_PAD_X() * 0.5,
        sz::EDIT_PAD_Y() + grid.height as f32 * sz::EDIT_LINE(),
    );
    let anchor = |(row, col): (usize, usize)| {
        // a note's words are not on the grid: from its caret back to the keyword's start
        if let Some(c) = caret {
            let typed = screen.cursor.1.saturating_sub(col) as f32;
            return Anchor {
                x: f32::from(c.left()) - typed * sz::REPLY_FONT() * 0.52,
                top: f32::from(c.top()),
                bottom: f32::from(c.bottom()),
                room,
            };
        }
        let top = sz::EDIT_PAD_Y() + row as f32 * sz::EDIT_LINE();
        let (x, bottom) = (left + col as f32 * cell_w, top + sz::EDIT_LINE());
        Anchor {
            x,
            top,
            bottom,
            room,
        }
    };
    let menu = ext.cmp.menu.as_ref();
    let cmd = band.above(menu.map_or(0, |m| m.cell.1));
    let menu_a = menu.filter(|m| !m.cmdline).map(|m| anchor(m.cell));
    let sig_a = ext.cmp.sig.as_ref().map(|s| anchor(s.1));
    super::cmp_place::floats(&ext.cmp, menu_a, sig_a, cmd, cell_w, theme)
}

/// What nvim has to say after the header's path: the register being recorded, the keys of an
/// unfinished command, and a one-line message (a typed command's output as `:pwd › …` in a
/// capsule, anything else as plain words in its tint).
pub fn words(ext: &Ext) -> Vec<State> {
    let say = |text: String, tint: Tint| State { text, tint };
    let mut out = Vec::new();
    if ext.cmdline.is_some() {
        return out;
    }
    out.extend(
        ext.recording()
            .map(|r| say(format!("● @{r}"), Tint::Accent)),
    );
    out.extend(ext.pending().map(|p| say(p, Tint::Faint)));
    let Some(m) = ext.message.as_ref().filter(|m| m.in_header()) else {
        return out;
    };
    let (text, more) = m.first();
    out.push(match &m.command {
        Some(c) if m.is_error() => say(format!("{c} › {text}"), Tint::Fail),
        Some(c) if m.is_warning() => say(format!("{c} › {text}"), Tint::Asks),
        Some(c) => say(format!("{c} › {text}"), Tint::Plain),
        None if m.is_error() => say(text.to_owned(), Tint::Error),
        None if m.is_warning() => say(text.to_owned(), Tint::Warning),
        None => say(text.to_owned(), Tint::Quiet),
    });
    out.extend((more > 0).then(|| say(format!("+{more}"), Tint::Faint)));
    out
}

pub(super) fn mono() -> Div {
    div()
        .font_family(fonts::MONO)
        .text_size(px(sz::EDIT_FONT()))
        .line_height(px(sz::EDIT_LINE()))
        .whitespace_nowrap()
}

fn tone(m: &Message, theme: &Theme) -> Hsla {
    if m.is_error() {
        theme.red
    } else if m.is_warning() {
        theme.yellow
    } else {
        theme.text
    }
}

/// A message of several lines on a sheet at the column's foot.
fn sheet(m: &Message, theme: &Theme) -> AnyElement {
    let lines: Vec<&str> = m.text.trim_end_matches('\n').lines().collect();
    let colour = tone(m, theme);
    let skip = lines.len().saturating_sub(SHEET_LINES);
    let rows = lines[skip..].iter().map(|l| div().child((*l).to_owned()));
    mono()
        .absolute()
        .left(px(sz::EDIT_PAD_X() * 0.5))
        .right(px(sz::EDIT_PAD_X() * 0.5))
        .bottom(px(sz::NOTE_PAD_Y() * 0.25))
        .px(px(sz::EDIT_PAD_X() * 0.5))
        .py(px(sz::EDIT_LINE() * 0.4))
        .rounded(px(sz::TILE_RADIUS()))
        .bg(theme.pick_sheet)
        .border_1()
        .border_color(theme.rule)
        .shadow(crate::theme::shadows(&theme.lift))
        .text_color(colour)
        .overflow_hidden()
        .children(rows)
        .into_any_element()
}

/// The first row shown, so the selected one stays in view.
fn first_row(m: &Menu) -> usize {
    let sel = m.selected.unwrap_or(0);
    let last = m.items.len().saturating_sub(MENU_ROWS);
    sel.saturating_sub(MENU_ROWS - 1).min(last)
}

/// The menu under the anchor cell, or above the command line's text.
fn menu(m: &Menu, theme: &Theme, (cell_w, left): (f32, f32), band: &Band) -> AnyElement {
    let start = first_row(m);
    let rows = m.items.iter().enumerate().skip(start).take(MENU_ROWS);
    let row = |(i, (word, kind, extra)): (usize, &(String, String, String))| {
        let on = m.selected == Some(i);
        let side = format!("{kind} {extra}").trim().to_owned();
        div()
            .flex()
            .gap(px(sz::BAR_GAP() * 2.0))
            .justify_between()
            .px(px(cell_w))
            .rounded(px(sz::CAPSULE_RADIUS()))
            .when(on, |d| d.bg(theme.pick_sel).font_weight(FontWeight::MEDIUM))
            .child(word.clone())
            .child(div().text_color(theme.bar_muted).child(side))
    };
    let at = mono()
        .absolute()
        .min_w(px(cell_w * 12.0))
        .p(px(3.0))
        .rounded(px(sz::TILE_RADIUS()))
        .bg(theme.pick_sheet)
        .border_1()
        .border_color(theme.rule)
        .shadow(crate::theme::shadows(&theme.lift))
        .text_color(theme.text)
        .children(rows.map(row));
    let edge = cell_w + 3.0;
    if m.on_cmdline {
        let (x, foot) = band.above(m.at.1);
        let h = m.items.len().min(MENU_ROWS) as f32 * sz::EDIT_LINE() + 8.0;
        return at
            .left(px((x - edge).max(0.0)))
            .top(px(foot - h))
            .into_any_element();
    }
    let top = sz::EDIT_PAD_Y() + (m.at.0 + 1) as f32 * sz::EDIT_LINE();
    at.left(px((left + m.at.1 as f32 * cell_w - edge).max(0.0)))
        .top(px(top))
        .into_any_element()
}

impl super::view::EditorView {
    /// A new message goes away by itself after its linger (iter-864's), with one timer.
    pub(super) fn expire_message(&mut self, cx: &mut Context<Self>) {
        let ext = &self.screen.ext;
        let Some(m) = ext.message.as_ref().filter(|_| ext.seq != self.linger.0) else {
            return;
        };
        let (seq, wait) = (ext.seq, m.linger());
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |v, cx| {
                if v.screen.ext.seq == seq && v.screen.ext.message.take().is_some() {
                    cx.notify();
                }
            })
            .ok();
        });
        self.linger = (seq, task);
    }
}
