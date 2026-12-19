//! A note's outline in the left margin (iter-864's margins, "editorial"): its numbered sections and italic sub-sections, the cursor's section marked by a short rule; a click puts nvim's cursor on that heading.

use gpui::{AnyElement, div, prelude::*, px};

use crate::fonts::SANS;
use crate::theme::Theme;

/// A heading in the outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    /// Its source line (1-based).
    pub line: usize,
    pub text: String,
    /// A sub-section (italic, no number).
    pub sub: bool,
    /// Its section's number.
    pub num: usize,
}

/// A heading of the outline was clicked: go to source line `0` (1-based).
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = valerie, no_json)]
pub struct GoLine(pub usize);

/// The margin's width and its gap to the reading column.
const WIDTH: f32 = 168.0;
const GAP: f32 = 28.0;
const FONT: f32 = 12.0;
const ROW: f32 = 20.0;
const RULE: f32 = 10.0;

/// The ATX headings outside code fences, as (line, level, words).
fn headings(lines: &[String]) -> Vec<(usize, usize, String)> {
    let mut fence = false;
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
        }
        let level = t.chars().take_while(|&c| c == '#').count();
        if fence || !(1..=6).contains(&level) || !t[level..].starts_with([' ', '\t']) {
            continue;
        }
        let words = t[level..].trim().trim_end_matches('#').trim_end();
        let words = words.replace(['*', '_', '`'], "");
        if !words.is_empty() {
            out.push((i + 1, level, words));
        }
    }
    out
}

/// The sections and their sub-sections. A note with one h1 has it as its title: its sections
/// are the next level down.
pub fn outline(lines: &[String]) -> Vec<Head> {
    let hs = headings(lines);
    let top = if hs.iter().filter(|h| h.1 == 1).count() > 1 {
        1
    } else {
        hs.iter().map(|h| h.1).filter(|&n| n > 1).min().unwrap_or(2)
    };
    let mut num = 0;
    hs.into_iter()
        .filter(|h| h.1 == top || h.1 == top + 1)
        .map(|(line, n, text)| {
            num += usize::from(n == top);
            let sub = n > top;
            Head {
                line,
                text,
                sub,
                num,
            }
        })
        .collect()
}

/// The heading the cursor (`line`, 1-based) is under.
pub fn current(heads: &[Head], line: usize) -> Option<usize> {
    heads.iter().rposition(|h| h.line <= line)
}

/// The margin, for the gutter left of the reading column (it ends `GAP` before it), `room`
/// px wide (its last frame's); None when it doesn't fit or the note has under two headings.
pub fn margin(heads: &[Head], line: usize, room: f32, theme: &Theme) -> Option<AnyElement> {
    if heads.len() < 2 || room < WIDTH + GAP {
        return None;
    }
    let on = current(heads, line);
    let rows = heads.iter().enumerate().map(|(i, h)| {
        let here = on == Some(i);
        let colour = if here { theme.text } else { theme.text_3 };
        let words = if h.sub {
            h.text.clone()
        } else {
            format!("{}  {}", h.num, h.text)
        };
        let rule = div()
            .w(px(RULE))
            .h(px(1.0))
            .mr(px(6.0))
            .when(here, |d| d.bg(theme.text));
        let target = h.line;
        div()
            .id(("outline", i))
            .h(px(ROW))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(rule)
            .child(
                div()
                    .when(h.sub, |d| d.pl(px(12.0)).italic())
                    .text_color(colour)
                    .truncate()
                    .child(words),
            )
            .on_click(move |_, window, cx| window.dispatch_action(Box::new(GoLine(target)), cx))
    });
    let el = div()
        .mt(px(48.0))
        .mr(px(GAP))
        .w(px(WIDTH))
        .flex_shrink_0()
        .font_family(SANS)
        .text_size(px(FONT))
        .children(rows);
    Some(el.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::{current, outline};

    #[test]
    fn sections_under_one_title_are_numbered() {
        let note = "# Title\n\n## One\n### a\n```\n## not\n```\n## Two\n#### deep\n#nope";
        let lines: Vec<String> = note.lines().map(String::from).collect();
        let heads = outline(&lines);
        let got: Vec<_> = heads
            .iter()
            .map(|h| (h.line, h.text.as_str(), h.sub, h.num))
            .collect();
        assert_eq!(
            got,
            [
                (3, "One", false, 1),
                (4, "a", true, 1),
                (8, "Two", false, 2)
            ]
        );
        let cases = [(1, None), (3, Some(0)), (5, Some(1)), (9, Some(2))];
        for (line, want) in cases {
            assert_eq!(current(&heads, line), want, "line {line}");
        }
    }
}
