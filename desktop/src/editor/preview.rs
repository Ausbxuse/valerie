//! A note rendered: its Markdown (as nvim holds it now) in the reading column, in the same prose as the agents' replies, scrolled by the wheel or by the editor following nvim's cursor.

use gpui::{Bounds, Context, Div, ScrollHandle, Stateful, Window, div, prelude::*, px};

use std::path::Path;

use super::backlinks::OpenBacklink;
use super::caret_input::RichCaret;
use super::live::{Live, Read};
use super::live_el::{self, Caret};
use super::note_rows::NoteRows;
use super::outline::GoLine;
use super::view::EditorView;
use super::windows::Place;
use crate::agents::prose_el;
use crate::agents::prose_el::disc::TaskClicked;
use crate::theme::{Theme, size as sz};

/// The text column's width in the page `scroll` tracks (its last frame's).
pub fn column(scroll: &ScrollHandle) -> f32 {
    let page = f32::from(scroll.bounds().size.width);
    match page > 0.0 {
        true => sz::COLUMN_MAX().min(page - 2.0 * sz::COLUMN_GUTTER()),
        false => sz::COLUMN_MAX(),
    }
}

/// The note `live` (its pictures read from its folder, on `host` when it is a remote window's),
/// the `caret` over its texts; its `path` and the cursor's `line` for the margins.
pub fn note(
    live: &Live,
    (path, line): (Option<&str>, usize),
    host: Option<&str>,
    theme: &Theme,
    (rich, caret): (&RichCaret, Option<Caret>),
    scroll: &ScrollHandle,
) -> Stateful<Div> {
    let media = prose_el::Media {
        dir: path
            .and_then(|p| Path::new(p).parent())
            .map(Path::to_path_buf),
        host: host.map(str::to_owned),
        open: None,
    };
    let mut sel = rich.sel.clone();
    (sel.sel, sel.note) = (live.picked, true);
    let text = NoteRows {
        to: caret.as_ref().and_then(|c| c.moved_to(&rich.seen)),
        note: prose_el::note_el::Note {
            blocks: live.read.blocks.clone(),
            src: live.read.src.clone(),
            theme: theme.clone(),
            copied: rich.copied.clone(),
            sel,
            media,
        },
        read: live.base.clone(),
        heights: rich.heights.clone(),
        scroll: scroll.clone(),
        glide: caret
            .as_ref()
            .and_then(|c| (!c.snap).then(|| rich.seen.follow.clone())),
    };
    let (hits, seen) = (rich.sel.hits.clone(), rich.seen.clone());
    let typed = caret.as_ref().map(|c| c.preedit.clone());
    let typed = typed.filter(|t| !t.is_empty());
    let over = typed.map(|t| live_el::preedit(t, &seen, theme));
    let lit = caret.map(|c| live_el::layer(c, hits, seen, scroll.clone(), theme));
    let column = div()
        .relative()
        .w_full()
        .max_w(px(sz::COLUMN_MAX() + 2.0 * sz::COLUMN_GUTTER()))
        .mx_auto()
        .px(px(sz::COLUMN_GUTTER()))
        .pt(px(sz::NOTE_PAD_Y()))
        .pb(px(sz::NOTE_PAD_Y() * 4.0))
        .child(text)
        .children(lit)
        .children(over);
    let body = div()
        .id("editor-note")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .child(column);
    let margins = margins(live, (path, line), theme, scroll);
    div()
        .id("editor-page")
        .relative()
        .size_full()
        .child(body)
        .child(margins)
}

/// The rendered note over the grid in its own window's cells (a split), on the page's ground.
pub fn in_window(note: Stateful<Div>, at: Place, cell_w: f32, theme: &Theme) -> Div {
    div()
        .absolute()
        .left(px(sz::EDIT_PAD_X() + at.col as f32 * cell_w))
        .top(px(sz::EDIT_PAD_Y() + at.row as f32 * sz::EDIT_LINE()))
        .w(px(at.width as f32 * cell_w))
        .h(px(at.height as f32 * sz::EDIT_LINE()))
        .bg(theme.page)
        .overflow_hidden()
        .child(note)
}

/// The note's page, a clicked task's disc toggling it (through nvim, so `u` undoes it).
pub fn tasks(page: Div, cx: &mut Context<EditorView>) -> Div {
    let page = page.on_action(cx.listener(|v: &mut EditorView, g: &GoLine, _, _| {
        v.send(&format!("<Esc>{}Gzz", g.0));
    }));
    let page = page.on_action(cx.listener(|v: &mut EditorView, o: &OpenBacklink, _, _| {
        v.open_file(&o.0, u32::try_from(o.1).ok());
    }));
    page.on_action(cx.listener(|v: &mut EditorView, t: &TaskClicked, _, _| {
        let found = v
            .notes
            .rich()
            .and_then(|l| task_line(l, &Read::of(l, None), t.0));
        if let Some((line, col, done)) = found {
            let mark = if done { "<Space>" } else { "x" };
            v.send(&format!("<Esc>{line}G{col}|r{mark}"));
        }
    }))
}

/// The task in block `block`: its source line (1-based), its mark's column (1-based) and done.
pub fn task_line(lines: &[String], read: &Read, block: usize) -> Option<(usize, usize, bool)> {
    let line = read.src.at.get(block)?.0;
    let (col, done) = task_mark(lines.get(line - 1)?)?;
    Some((line, col, done))
}

/// A task line's mark (the character in `[ ]`): its column (1-based) and whether it is done.
fn task_mark(line: &str) -> Option<(usize, bool)> {
    let body = line.trim_start();
    let rest = body.strip_prefix(['-', '*', '+']).or_else(|| {
        body.trim_start_matches(|c: char| c.is_ascii_digit())
            .strip_prefix(['.', ')'])
    })?;
    let after = rest.strip_prefix(' ')?.trim_start();
    let mark = after.strip_prefix('[')?.chars().next()?;
    after[1 + mark.len_utf8()..]
        .starts_with(']')
        .then_some(())?;
    let col = line.len() - after.len() + 2;
    match mark {
        ' ' => Some((col, false)),
        'x' | 'X' => Some((col, true)),
        _ => None,
    }
}

impl EditorView {
    /// The rendered note's page: the caret on it, nvim fitted to it; the other split windows as
    /// nvim draws them.
    pub(super) fn rich_page(
        &self,
        page: Div,
        (lines, live): (&[String], &Live),
        window: &Window,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        super::backlinks::follow(self.notes.path(), self.host.as_deref(), cx);
        let focused = self.focus.is_focused(window) && window.is_window_active();
        let caret = self.rich_caret(live, focused);
        let at = (self.notes.path(), self.notes.line.0);
        let host = self.host.as_deref();
        let note = note(live, at, host, theme, (&self.caret, caret), &self.preview);
        let page = super::caret_input::press(tasks(page, cx), cx);
        let page = page.children(self.note_card(theme));
        match self.screen.wins.split() {
            Some(at) => page
                .child(self.grid(window, theme, cx))
                .children(self.other_notes(at, theme))
                .child(in_window(note, at, self.cell_w, theme)),
            None => page
                .child(self.fitted(cx))
                .child(note)
                .child(super::facts::foot(
                    (live.read.words, lines.len() as u64),
                    &self.notes,
                    &self.file,
                    theme,
                )),
        }
    }

    /// Where the note's text starts across the page, and the caret's cell in it (page px).
    /// The reading column's text edges (centred: the same margin each side), the page's height
    /// and the caret, for the chrome.
    pub(super) fn rich_place(&self) -> super::chrome::Place {
        let room = f32::from(self.preview.bounds().size.width) - sz::COLUMN_MAX();
        let left = (room / 2.0).max(0.0) + sz::COLUMN_GUTTER();
        let page = self.preview.bounds().origin;
        let rect = self.caret.seen.rect.get();
        let caret = rect.map(|r| Bounds::new(r.origin - page, r.size));
        (left, left, self.page_h, caret)
    }
}

/// The margins beside the note's column: its outline on the left, the notes linking to it on
/// the right.
fn margins(
    live: &Live,
    (path, line): (Option<&str>, usize),
    theme: &Theme,
    scroll: &ScrollHandle,
) -> Div {
    let room = (f32::from(scroll.bounds().size.width) - sz::COLUMN_MAX()) / 2.0;
    let outline = super::outline::margin(&live.read.heads, line, room, theme);
    let backlinks = super::backlinks::margin(path, room, theme);
    let gutter = || {
        div()
            .flex_basis(px(0.0))
            .flex_grow()
            .min_w_0()
            .overflow_hidden()
    };
    div()
        .absolute()
        .inset_0()
        .flex()
        .child(gutter().flex().justify_end().children(outline))
        .child(div().flex_basis(px(sz::COLUMN_MAX())).min_w_0())
        .child(gutter().children(backlinks))
}

#[cfg(test)]
mod tests {
    use super::task_line;
    use crate::editor::live::Read;

    #[test]
    fn a_disc_finds_its_task_line() {
        let note = "# Plan\n\n- [ ] Tea\n  - [x] Milk\n1. [ ] Bank\n- plain [ ]\n\n* [X] Done";
        let lines: Vec<String> = note.lines().map(String::from).collect();
        let read = Read::of(&lines, None);
        let cases = [
            (1, Some((3, 4, false))),
            (2, Some((4, 6, true))),
            (3, Some((5, 5, false))),
            (4, None),
            (5, Some((8, 4, true))),
            (0, None),
        ];
        for (block, want) in cases {
            assert_eq!(task_line(&lines, &read, block), want, "block {block}");
        }
    }
}
