//! The files column's drawing: parent / current / preview panes split by hairlines, yazi's rows
//! (a quiet Nerd Font glyph, the name, the linemode at the right), the filter prompt on top.

use std::path::Path;

use gpui::{AnyElement, Div, ObjectFit, Window, div, img, prelude::*, px, relative};

use super::listing::Listing;
use super::preview::Preview;
use super::row::{Look, row};
use super::view::FilesView;
use crate::fonts::{MONO, SANS};
use crate::theme::{Theme, size as sz};

impl FilesView {
    pub(super) fn body(&mut self, window: &Window) -> AnyElement {
        let th = Theme::current(window);
        let chrome = sz::SHEET_HEADER() + 2.0 * sz::SHEET_MARGIN() + sz::FILES_CRUMB();
        let room = f32::from(window.viewport_size().height) - chrome;
        let rows = ((room / sz::FILES_ROW()).floor() as usize).max(1);
        self.scroll_to(rows);
        let now = chrono::Utc::now().timestamp();
        let look = Look {
            th: &th,
            linemode: self.nav.opts.linemode,
            show_symlink: self.nav.opts.show_symlink,
            now,
            filter: &self.nav.filter,
        };
        let parent = self.parent_pane(&look, rows);
        let current = self.current_pane(&look, rows);
        let preview = self.preview_pane(&look, rows);
        let pane = |share: Option<f32>| {
            let d = div()
                .h_full()
                .min_w_0()
                .overflow_hidden()
                .py(px(sz::FILES_PAD()));
            match share {
                Some(s) => d
                    .w(relative(s))
                    .flex_none()
                    .border_r_1()
                    .border_color(th.line),
                None => d.flex_1(),
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(SANS)
            .children(self.prompt(&th))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(pane(Some(sz::FILES_PARENT_SHARE)).child(parent))
                    .child(pane(Some(sz::FILES_LIST_SHARE)).child(current))
                    .child(pane(None).child(preview)),
            )
            .into_any_element()
    }

    /// The filter's prompt while typed or kept.
    fn prompt(&self, th: &Theme) -> Option<Div> {
        let nav = &self.nav;
        (nav.typing || !nav.filter.is_empty()).then(|| {
            let caret = if nav.typing { "▏" } else { "" };
            div()
                .h(px(sz::FILES_CRUMB()))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(sz::FILES_PAD()))
                .px(px(2.0 * sz::FILES_PAD()))
                .border_b_1()
                .border_color(th.line)
                .font_family(MONO)
                .text_size(px(sz::FILES_META()))
                .child(div().text_color(th.text_3).child("filter"))
                .child(
                    div()
                        .text_color(th.text)
                        .child(format!("{}{caret}", nav.filter)),
                )
        })
    }

    fn parent_pane(&self, look: &Look, rows: usize) -> Div {
        let Some(up) = self.nav.cwd.parent() else {
            return div();
        };
        let Some((l, idx)) = self.nav.rows_of(up) else {
            return div();
        };
        let me = self.nav.cwd.file_name().map(|n| n.to_string_lossy());
        let at = idx
            .iter()
            .position(|&i| Some(l.entries[i].name.as_str()) == me.as_deref());
        let at = at.unwrap_or(0);
        let top = at
            .saturating_sub(rows / 2)
            .min(idx.len().saturating_sub(rows));
        list(look, l, &idx, top, rows, Some(at), false)
    }

    fn current_pane(&self, look: &Look, rows: usize) -> Div {
        let th = look.th;
        let Some(l) = self.nav.dirs.get(&self.nav.cwd) else {
            return note(th, "…");
        };
        if let Some(err) = &l.error {
            return note(th, err).text_color(th.red);
        }
        if self.nav.rows.is_empty() {
            return note(
                th,
                if self.nav.filter.is_empty() {
                    "empty"
                } else {
                    "no match"
                },
            );
        }
        let at = Some(self.nav.sel);
        list(look, l, &self.nav.rows, self.top, rows, at, true)
    }

    fn preview_pane(&self, look: &Look, rows: usize) -> Div {
        let th = look.th;
        let Some((entry, path)) = self.nav.selected() else {
            return div();
        };
        if entry.is_dir {
            return match self.nav.rows_of(&path) {
                Some((l, idx)) if l.error.is_some() || idx.is_empty() => {
                    note(th, l.error.as_deref().unwrap_or("empty"))
                }
                Some((l, idx)) => list(look, l, &idx, 0, rows, None, false),
                None => div(),
            };
        }
        match self.preview.as_ref().filter(|(p, _)| *p == path) {
            Some((_, Preview::Text(lines))) => text(th, lines, rows),
            Some((_, Preview::Picture(p))) => picture(p),
            Some((_, Preview::About(s))) => note(th, s),
            None => div(),
        }
    }
}

fn list(
    look: &Look,
    l: &Listing,
    idx: &[usize],
    top: usize,
    n: usize,
    at: Option<usize>,
    meta: bool,
) -> Div {
    let shown = idx.iter().enumerate().skip(top).take(n);
    let rows = shown.map(|(k, &i)| row(look, &l.entries[i], at == Some(k), meta));
    div().px(px(sz::FILES_PAD())).children(rows)
}

fn note(th: &Theme, s: &str) -> Div {
    div()
        .px(px(2.0 * sz::FILES_PAD()))
        .text_size(px(sz::FILES_FONT()))
        .text_color(th.text_3)
        .child(s.to_owned())
}

fn text(th: &Theme, lines: &[String], rows: usize) -> Div {
    let n = (rows as f32 * sz::FILES_ROW() / sz::FILES_PREVIEW_LINE()) as usize + 1;
    let shown = lines.iter().take(n).map(|l| div().child(l.clone()));
    div()
        .px(px(2.0 * sz::FILES_PAD()))
        .font_family(MONO)
        .text_size(px(sz::FILES_PREVIEW_FONT()))
        .line_height(px(sz::FILES_PREVIEW_LINE()))
        .text_color(th.text_2)
        .whitespace_nowrap()
        .children(shown)
}

pub(crate) fn picture(path: &Path) -> Div {
    let pic = img(path.to_path_buf())
        .size_full()
        .object_fit(ObjectFit::Contain);
    div().size_full().p(px(2.0 * sz::FILES_PAD())).child(pic)
}
