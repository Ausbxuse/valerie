//! One row of the files column as yazi draws it: a quiet Nerd Font glyph, the name (filter
//! matches in the accent, `name -> target` for links), the linemode at the right.

use std::ops::Range;

use gpui::{Div, FontWeight, HighlightStyle, StyledText, div, prelude::*, px};

use super::glyphs;
use super::listing::{Entry, human_size, mtime_label, perm_string};
use super::order::Linemode;
use crate::fonts::MONO;
use crate::picker::rank::Query;
use crate::theme::{Theme, size as sz};

/// How the rows are drawn.
pub struct Look<'a> {
    pub th: &'a Theme,
    pub linemode: Linemode,
    pub show_symlink: bool,
    pub now: i64,
    pub filter: &'a str,
}

/// The linemode text of a row (the user's yazi.toml: mtime).
fn meta_text(look: &Look, e: &Entry) -> String {
    match look.linemode {
        Linemode::None => String::new(),
        Linemode::Size if e.is_dir => String::new(),
        Linemode::Size => human_size(e.size),
        Linemode::Mtime => mtime_label(e.mtime, look.now),
        Linemode::Permissions => perm_string(e.mode, e.is_dir, e.is_link),
    }
}

fn glyph(th: &Theme, e: &Entry) -> (char, gpui::Hsla) {
    if e.broken {
        (glyphs::LINK_BROKEN, th.red)
    } else if e.is_dir && e.is_link {
        (glyphs::DIR_LINK, th.text_2)
    } else if e.is_dir {
        (glyphs::DIR, th.text_2)
    } else {
        (glyphs::for_name(&e.name), th.text_3)
    }
}

/// The byte ranges of the filter's matched characters in `name`.
fn matched(name: &str, filter: &str) -> Vec<Range<usize>> {
    let Some((_, at)) = Query::text(filter)
        .find(name)
        .filter(|_| !filter.is_empty())
    else {
        return Vec::new();
    };
    let chars = name.char_indices().enumerate();
    let hit = chars.filter(|(k, _)| at.contains(k));
    hit.map(|(_, (b, c))| b..b + c.len_utf8()).collect()
}

/// The name (with `-> target` for a link) and its highlights.
fn label(look: &Look, e: &Entry) -> StyledText {
    let th = look.th;
    let accent = HighlightStyle {
        color: Some(th.accent),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    let mut hls: Vec<_> = matched(&e.name, look.filter)
        .into_iter()
        .map(|r| (r, accent))
        .collect();
    let mut label = e.name.clone();
    if let Some(t) = e.link_target.as_ref().filter(|_| look.show_symlink) {
        let a = label.len();
        label.push_str(" -> ");
        label.push_str(t);
        let quiet = HighlightStyle {
            color: Some(if e.broken { th.red } else { th.text_3 }),
            ..Default::default()
        };
        hls.push((a..label.len(), quiet));
    }
    StyledText::new(label).with_highlights(hls)
}

pub fn row(look: &Look, e: &Entry, sel: bool, meta: bool) -> Div {
    let th = look.th;
    let (ch, tint) = glyph(th, e);
    let ink = match () {
        _ if e.broken => th.red,
        _ if e.hidden() => th.text_2,
        _ => th.text,
    };
    let meta = if meta {
        meta_text(look, e)
    } else {
        String::new()
    };
    div()
        .h(px(sz::FILES_ROW()))
        .flex()
        .items_center()
        .gap(px(sz::FILES_PAD()))
        .px(px(sz::FILES_PAD()))
        .whitespace_nowrap()
        .when(sel, |d| d.bg(th.bg_2).rounded(px(sz::FILES_ROW_RADIUS())))
        .child(
            div()
                .w(px(sz::FILES_GLYPH_W()))
                .flex_none()
                .flex()
                .justify_center()
                .font_family(MONO)
                .text_size(px(sz::FILES_GLYPH()))
                .text_color(tint)
                .child(ch.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(sz::FILES_FONT()))
                .text_color(ink)
                .child(label(look, e)),
        )
        .when(!meta.is_empty(), |d| {
            let m = div()
                .flex_none()
                .text_size(px(sz::FILES_META()))
                .text_color(th.text_3);
            d.child(m.child(meta))
        })
}

#[cfg(test)]
mod tests {
    use super::matched;

    #[test]
    fn filter_matches_are_byte_ranges() {
        assert_eq!(matched("main.rs", "mr"), [0..1, 5..6]);
        assert_eq!(matched("été.md", "md"), [6..7, 7..8]);
        assert!(matched("main.rs", "").is_empty());
    }
}
