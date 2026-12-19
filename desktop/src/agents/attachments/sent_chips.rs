//! A sent message's context drawn above its bubble as quiet pills (iter-864's look: an icon
//! and the file, quote, command, page or paste). A paste or quote clicked opens to its text in
//! mono under the pill; a command's pill becomes a card: the whole command, its output, copy.

use gpui::{AnyElement, Div, HighlightStyle, SharedString, div, prelude::*, px, relative};

use super::sent_context::SentChip;
use crate::agents::cmd_box::shifted;
use crate::agents::copy;
use crate::agents::rows::Ctx;
use crate::fonts::{MONO, SANS};
use crate::icons::icon;
use crate::syntax;
use crate::theme::Theme;
use crate::theme::size::{BUBBLE_SHARE, CODE_FONT, cp};

/// Lines an open paste shows before "Show all", and a command's output.
const PASTE_LINES: usize = 40;
const OUTPUT_LINES: usize = 12;

/// The key a chip's open state is kept under: its row's, so `toggle` redraws that row.
pub fn chip_key(row: &str, i: usize) -> String {
    format!("{row}#chip{i}")
}

/// Row `key`'s context chips, right-aligned above its bubble.
pub fn chips(key: &str, chips: &[SentChip], cx: &Ctx) -> AnyElement {
    let cells = chips.iter().enumerate().map(|(i, c)| {
        let ck = chip_key(key, i);
        let open = cx.open.contains(&ck);
        if let Some(cmd) = c.command.as_ref().filter(|_| open) {
            return command(&ck, cmd, &c.text, cx);
        }
        let pill = pill(&ck, c, open, cx);
        match open && c.opens() {
            true => div()
                .w_full()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(cp(4.0)))
                .child(pill)
                .child(
                    panel(cx.theme)
                        .py(px(cp(8.0)))
                        .text_color(cx.theme.text_2)
                        .children(text(&ck, &c.text, PASTE_LINES, cx)),
                )
                .into_any_element(),
            false => pill,
        }
    });
    // a definite width, so the pills wrap where they are drawn (max-content let a second row
    // hang behind the bubble)
    div()
        .w(relative(BUBBLE_SHARE))
        .mb(px(cp(8.0)))
        .flex()
        .flex_wrap()
        .justify_end()
        .gap(px(cp(4.0)))
        .children(cells)
        .into_any_element()
}

/// One pill: a border, the page's ground, 14 px words (a file's in mono); a paste's chevron.
fn pill(ck: &str, c: &SentChip, open: bool, cx: &Ctx) -> AnyElement {
    let t = cx.theme;
    let l = c.label.as_str();
    let paste = l.starts_with("Pasted text");
    let (glyph, words, mono) = match l.strip_prefix("$ ") {
        Some(cmd) => ("terminal", cmd, false),
        None if paste => ("file", l, false),
        None if l.contains(['.', '/', ':']) => ("braces", l, true),
        None => ("globe", l, false),
    };
    let label = div()
        .when(mono, |d| d.font_family(MONO).text_size(px(CODE_FONT())))
        .child(words.to_owned());
    let chevron = c.opens() && c.command.is_none();
    let (on_toggle, at, hover) = (cx.on_toggle.clone(), ck.to_owned(), t.hover);
    div()
        .id(SharedString::from(format!("sent-chip-{ck}")))
        .h(px(cp(32.0)))
        .flex()
        .items_center()
        .gap(px(cp(6.0)))
        .px(px(cp(12.0)))
        .rounded_full()
        .border_1()
        .border_color(t.line)
        .bg(t.bg)
        .font_family(SANS)
        .text_size(px(cp(14.0)))
        .text_color(t.text_2)
        .whitespace_nowrap()
        .child(small(glyph, t))
        .child(label)
        .when(chevron, |d| {
            d.child(small(if open { "chev-down" } else { "chev-right" }, t))
        })
        .when(c.opens(), |d| {
            d.cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(move |_, window, cx| on_toggle(&at, window, cx))
        })
        .into_any_element()
}

fn small(name: &'static str, t: &Theme) -> gpui::Svg {
    icon(name)
        .size(px(cp(16.0)))
        .flex_none()
        .text_color(t.text_3)
}

/// An open chip's card, the bubble's share wide: mono at the code size.
fn panel(t: &Theme) -> Div {
    div()
        .w_full()
        .px(px(cp(12.0)))
        .rounded(px(cp(10.0)))
        .border_1()
        .border_color(t.line)
        .bg(t.bg)
        .font_family(MONO)
        .text_size(px(CODE_FONT()))
}

/// A sent text's lines, their spaces kept: the first `most`, then "Show all N lines".
fn text(ck: &str, text: &str, most: usize, cx: &Ctx) -> Vec<AnyElement> {
    let all_key = format!("{ck}:all");
    let all = cx.open.contains(&all_key);
    let lines: Vec<&str> = text.lines().collect();
    let shown = lines.iter().take(if all { lines.len() } else { most });
    let shown = shown.map(|l| {
        let l = l.replace('\t', "    ");
        let l = if l.is_empty() { " ".to_owned() } else { l };
        div().child(l).into_any_element()
    });
    let label = match all {
        true => "Show less".to_owned(),
        false => format!("Show all {} lines", lines.len()),
    };
    let toggle = cx.on_toggle.clone();
    let more = (lines.len() > most).then(|| {
        div()
            .id(SharedString::from(format!("sent-all-{ck}")))
            .mt(px(cp(4.0)))
            .font_family(SANS)
            .text_color(cx.theme.text_2)
            .cursor_pointer()
            .child(label)
            .on_click(move |_, window, cx| toggle(&all_key, window, cx))
            .into_any_element()
    });
    shown.chain(more).collect()
}

/// A command's chip open: the whole command wrapped in the shell's colours (a click folds it),
/// a copy button, and under a hairline the output sent with it.
fn command(ck: &str, cmd: &str, output: &str, cx: &Ctx) -> AnyElement {
    let t = cx.theme;
    let hl = syntax::spans("sh", &[cmd], t.dark);
    let dim = HighlightStyle {
        color: Some(t.text_3),
        ..Default::default()
    };
    let spans = shifted(hl.as_ref().and_then(|h| h.first()), true, dim);
    let (toggle, at) = (cx.on_toggle.clone(), ck.to_owned());
    let id = format!("sent-copy-{ck}");
    let copy = copy::button(id, cmd.to_owned(), cp(32.0), cx.copied, t);
    let glyph = div().h(px(cp(32.0))).flex().items_center();
    let line = syntax::line(&format!("$ {cmd}"), Some(&spans));
    let words = div().flex_1().min_w_0().py(px(cp(6.0))).child(line);
    let fold = div()
        .id(SharedString::from(format!("sent-chip-{ck}")))
        .flex_1()
        .min_w_0()
        .flex()
        .gap(px(cp(6.0)))
        .cursor_pointer()
        .on_click(move |_, window, cx| toggle(&at, window, cx))
        .child(glyph.child(small("terminal", t)))
        .child(words);
    let head = div().flex().items_start().gap(px(cp(6.0)));
    let below = div()
        .mt(px(cp(4.0)))
        .pt(px(cp(6.0)))
        .border_t_1()
        .border_color(t.line)
        .text_color(t.text_3);
    panel(t)
        .py(px(cp(4.0)))
        .text_color(t.text_2)
        .child(head.child(fold).child(copy))
        .when(!output.is_empty(), |d| {
            d.child(below.children(text(ck, output, OUTPUT_LINES, cx)))
        })
        .into_any_element()
}
