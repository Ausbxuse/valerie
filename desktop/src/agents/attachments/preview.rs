//! A composer card's preview, as iter-864's chip_preview: a click on a card opens a popover above
//! the cards with its head (the path or the quote's place, mono), the body's first lines, "… N
//! more lines" and a quiet foot; a click outside, or the card again, closes it.

use std::io::Read;
use std::path::Path;

use gpui::{AnyElement, Context, Div, MouseButton, div, prelude::*, px};

use super::model::{Item, line_count};
use crate::agents::composer_view::ComposerView;
use crate::fonts::{MONO, SANS};
use crate::theme::Theme;
use crate::theme::size::cp;

/// The body's lines at most (iter-864's `PREVIEW_LINES`).
const LINES: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub head: String,
    pub body: String,
    pub more: usize,
    pub foot: String,
}

/// What card `item` previews; a picture has none (it shows itself). A file's start is read now.
pub fn of(item: &Item) -> Option<Preview> {
    let (head, text, foot) = match item {
        Item::Image(_) => return None,
        Item::File(path) => {
            let text = file_start(path);
            let foot = match (path.is_dir(), &text) {
                (true, _) => "a directory",
                (false, None) => "not readable as text",
                _ => "",
            };
            (
                path.display().to_string(),
                text.unwrap_or_default(),
                foot.into(),
            )
        }
        Item::Pasted(text) => {
            let n = line_count(text);
            let foot = format!("Pasted text · {n} line{}", if n == 1 { "" } else { "s" });
            (String::new(), text.clone(), foot)
        }
        Item::Quote(at, text) => (at.clone(), text.clone(), String::new()),
    };
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let shown = lines.len().min(LINES);
    let (body, more) = (lines[..shown].join("\n"), lines.len() - shown);
    Some(Preview {
        head,
        body,
        more,
        foot,
    })
}

/// A file's first 64 KB as text; none for a folder, an unreadable or a binary file.
fn file_start(path: &Path) -> Option<String> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(64 * 1024)
        .read_to_end(&mut buf)
        .ok()?;
    (!buf.contains(&0)).then_some(())?;
    String::from_utf8(buf).ok()
}

impl ComposerView {
    /// A click on card `i`: its preview opens, or closes when it was open.
    pub(super) fn toggle_preview(&mut self, i: usize, cx: &mut Context<Self>) {
        let open = self
            .attached
            .preview
            .as_ref()
            .is_some_and(|(at, _)| *at == i);
        self.attached.preview = match open {
            true => None,
            false => self.attached.items.get(i).and_then(of).map(|p| (i, p)),
        };
        cx.notify();
    }

    /// The open preview, over the box above the cards.
    pub(super) fn preview_el(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, p) = self.attached.preview.as_ref()?;
        let mono = |s: &str| {
            div()
                .font_family(MONO)
                .whitespace_nowrap()
                .child(s.to_owned())
        };
        let quiet = |s: String| div().text_size(px(cp(11.0))).text_color(t.text_3).child(s);
        let body = (!p.body.is_empty()).then(|| {
            let lines = p
                .body
                .lines()
                .map(|l| mono(if l.is_empty() { " " } else { l }));
            div()
                .id("card-preview-body")
                .max_h(px(cp(300.0)))
                .overflow_y_scroll()
                .children(lines)
        });
        let more = match p.more {
            0 => None,
            1 => Some("… 1 more line".to_string()),
            n => Some(format!("… {n} more lines")),
        };
        let pop = crate::picker::sheet::surface(t)
            .id("card-preview")
            .occlude()
            .w(relative_w())
            .p(px(cp(12.0)))
            .gap(px(cp(6.0)))
            .font_family(SANS)
            .text_size(px(cp(12.0)))
            .text_color(t.text_2)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                if v.attached.preview.take().is_some() {
                    cx.notify();
                }
            }))
            .when(!p.head.is_empty(), |d| {
                d.child(mono(&p.head).text_color(t.text))
            })
            .children(body)
            .children(more.map(quiet))
            .when(!p.foot.is_empty(), |d| d.child(quiet(p.foot.clone())));
        Some(above(pop).into_any_element())
    }
}

/// iter-864's popover: 80 % of the box wide.
fn relative_w() -> gpui::DefiniteLength {
    gpui::relative(0.8)
}

fn above(pop: impl IntoElement) -> Div {
    div()
        .absolute()
        .bottom_full()
        .left_0()
        .right_0()
        .pb(px(cp(8.0)))
        .child(pop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_previews_its_first_lines_and_how_many_more() {
        let text: String = (1..=30).map(|n| format!("line {n}\n")).collect();
        let p = of(&Item::Pasted(text)).unwrap();
        assert_eq!((p.body.lines().count(), p.more), (20, 10));
        assert_eq!(
            (p.head.as_str(), p.foot.as_str()),
            ("", "Pasted text · 30 lines")
        );
        let q = of(&Item::Quote("src/a.rs:3-4".into(), "a\nb".into())).unwrap();
        assert_eq!(
            (q.head.as_str(), q.body.as_str(), q.more),
            ("src/a.rs:3-4", "a\nb", 0)
        );
        let dir = of(&Item::File(std::env::temp_dir())).unwrap();
        assert_eq!(dir.foot, "a directory");
        assert_eq!(of(&Item::Image(Default::default())), None);
    }
}
