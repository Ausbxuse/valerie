//! An open command step's card, as iter-864: the `$` line in the shell's colours (nvim's, through
//! `syntax`), the `$` dim, a gap, then the output.

use gpui::{Div, HighlightStyle, ParentElement, Styled, div, px};

use super::prose_el::code_card;
use super::steps::{BODY_LINES, Step};
use crate::syntax::{self, Spans};
use crate::theme::Theme;
use crate::theme::size::cp;

/// The command's lines as shown: `$ ` before the first, two blanks before the rest.
pub fn dollar_lines(command: &str) -> Vec<String> {
    let lead = |i| if i == 0 { "$ " } else { "  " };
    let lines = command.trim().lines().enumerate();
    lines.map(|(i, l)| format!("{}{l}", lead(i))).collect()
}

/// `spans` of a command line moved past its two-character lead, the `$` in `dim`.
pub fn shifted(spans: Option<&Spans>, first: bool, dim: HighlightStyle) -> Spans {
    let dollar = first.then_some((0..1, dim));
    let moved = spans.into_iter().flatten();
    let moved = moved.map(|(r, st)| (r.start + 2..r.end + 2, *st));
    dollar.into_iter().chain(moved).collect()
}

/// The card under an open command step.
pub fn card(step: &Step, theme: &Theme) -> Div {
    let shown = dollar_lines(&step.command);
    let bare: Vec<&str> = shown.iter().map(|l| &l[2..]).collect();
    let hl = syntax::spans("sh", &bare, theme.dark);
    let dim = HighlightStyle {
        color: Some(theme.text_3),
        ..Default::default()
    };
    let input = shown.iter().enumerate().map(|(i, l)| {
        let spans = shifted(hl.as_ref().and_then(|h| h.get(i)), i == 0, dim);
        plain(syntax::line(l, Some(&spans))).text_color(theme.text_2)
    });
    let output = step.output.trim_end().lines().take(BODY_LINES);
    let output: Vec<String> = output.map(|l| l.replace('\t', "    ")).collect();
    let gap = (!output.is_empty() && !shown.is_empty()).then(|| div().h(px(cp(8.0))));
    let output = output.iter().map(|l| plain(syntax::line(l, None)));
    code_card::<&str>(&[], theme)
        .children(input)
        .children(gap)
        .children(output)
}

fn plain(el: gpui::AnyElement) -> Div {
    div().whitespace_nowrap().child(el)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dollar_line_leads_and_spans_move_past_it() {
        assert_eq!(dollar_lines(" ls\ncd x "), ["$ ls", "  cd x"]);
        let st = HighlightStyle::default();
        let spans = vec![(0..2, st)];
        assert_eq!(
            shifted(Some(&spans), true, st),
            vec![(0..1, st), (2..4, st)]
        );
        assert_eq!(shifted(None, false, st), vec![]);
    }
}
