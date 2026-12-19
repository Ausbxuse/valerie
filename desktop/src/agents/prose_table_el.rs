//! A pipe table drawn in iter-864's look: in a note framed (rounded hairline frame, header on the
//! code ground), in a reply plain; hairlines between rows, columns sized by their cells
//! (`prose_table_cols`), the whole table panning sideways when its words alone are too wide.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, px};

use super::super::code_pan::pan;
use super::super::prose::{Align, Span};
use super::super::prose_text::{At, para_el};
use super::super::sel_units::table_text;
use crate::theme::Theme;
use crate::theme::size::{NOTE_TABLE, REPLY_FONT, TABLE_RADIUS, cp};

#[path = "prose_table_cols.rs"]
mod cols;

/// A table in iter-864's look: (`framed`, a note's) a rounded hairline frame, a bold header on the
/// code ground, a hairline between rows, 12 px cell sides, 32 px rows. Columns as a browser's
/// auto table (`cols`), the same edges on every row; long cells wrap inside their column, and a
/// table whose words alone are wider than the column pans sideways whole, as a code block does.
pub fn table(
    (align, framed): (&[Align], bool),
    head: &[Vec<Span>],
    rows: &[Vec<Vec<Span>>],
    theme: &Theme,
    id: &str,
    at: At,
) -> AnyElement {
    let bases = table_text(head, rows).1;
    let bold = |c: &Vec<Span>| -> Vec<Span> {
        let mut c = c.clone();
        c.iter_mut().for_each(|s| s.style.bold = true);
        c
    };
    let all: Vec<Vec<Vec<Span>>> = std::iter::once(head.iter().map(bold).collect())
        .chain(rows.iter().cloned())
        .collect();
    let font = if framed { NOTE_TABLE().0 } else { REPLY_FONT() };
    let widths = cols::widths(&all, font);
    let n = all.len();
    let rows_el = all.iter().enumerate().map(|(ri, row)| {
        let cells = widths.iter().enumerate().map(|(ci, w)| {
            let spans = row.get(ci).map(Vec::as_slice).unwrap_or_default();
            let cell = w
                .cell(div())
                .flex()
                .px(px(cp(12.0)))
                .when(framed, |d| d.py(px(cp(6.0))));
            let cell = match align.get(ci) {
                Some(Align::Right) => cell.justify_end(),
                Some(Align::Center) => cell.justify_center(),
                _ => cell,
            };
            let base = bases[ri].get(ci).copied().unwrap_or(at.total);
            let at = Some(At { base, ..at });
            let text = para_el(spans, theme, &format!("{id}-{ri}-{ci}"), at);
            // left-set text takes the cell; aligned text its own width, so it can move
            let left = matches!(align.get(ci), None | Some(Align::Left | Align::None));
            cell.child(div().when(left, |d| d.flex_1()).min_w_0().child(text))
        });
        div()
            .flex()
            .w_full()
            .when(framed && ri == 0, |d| d.bg(theme.code_bg))
            .when(ri + 1 < n, |d| d.border_b(px(1.0)).border_color(theme.rule))
            .children(cells)
    });
    let body = div()
        .w_full()
        .min_w(px(cols::least(&widths)))
        .flex()
        .flex_col()
        .when(framed, |d| {
            d.overflow_hidden()
                .rounded(px(TABLE_RADIUS()))
                .border_1()
                .border_color(theme.rule)
                .text_size(px(NOTE_TABLE().0))
        })
        .line_height(px(if framed { NOTE_TABLE().1 } else { cp(32.0) }))
        .children(rows_el);
    pan(&format!("table-{id}"), body).into_any_element()
}
