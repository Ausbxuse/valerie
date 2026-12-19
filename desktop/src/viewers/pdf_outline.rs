//! The PDF's outline (its bookmarks) for the picker's symbols scope (`t`, as iter-864's TOC
//! picker), and a picked entry's jump: its page, at the line holding its title when found.

use gpui::Context;

use super::keys::Cmd;
use super::pdf_jump::stack_rect;
use super::pdf_view::PdfView;
use super::pdfium::{self, OutlineItem};
use super::words::PageWords;

/// A title's words, lower case, without punctuation.
fn tokens(s: &str) -> Vec<String> {
    let word = |w: &str| {
        w.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let words = s.split_whitespace().map(|w| word(w).to_lowercase());
    words.filter(|w| !w.is_empty()).collect()
}

/// The first line of `p` holding an outline title's words (its numbers aside), in points.
pub fn title_y(p: &PageWords, title: &str) -> Option<f32> {
    let want: Vec<String> = tokens(title)
        .into_iter()
        .filter(|t| !t.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if want.is_empty() {
        return None;
    }
    let holds = |l: &&super::words::Line| {
        let text = p.words[l.words.clone()].iter().map(|w| w.text.as_str());
        let have = tokens(&text.collect::<Vec<_>>().join(" "));
        let fits = have.len() >= want.len() && have.len() <= want.len() + 4;
        fits && have.windows(want.len()).any(|w| w == want.as_slice())
    };
    p.lines.iter().find(holds).map(|l| l.r[1])
}

impl PdfView {
    /// Reads the outline (after each load).
    pub fn read_outline(&mut self, cx: &mut Context<Self>) {
        let answer = pdfium::outline(&self.path);
        cx.spawn(async move |this, cx| {
            let items = answer.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = this.update(cx, |v, _| v.outline = items);
        })
        .detach();
    }

    pub fn outline(&self) -> &[OutlineItem] {
        &self.outline
    }

    /// A picked outline entry: its heading at the top of the view (a little room above), else its
    /// page's top; remembered in the jumplist.
    pub fn outline_jump(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(item) = self.outline.get(i).cloned() else {
            return;
        };
        let Some(words) = self.words_or_wait(Some(Cmd::Outline(i)), cx) else {
            return;
        };
        self.remember();
        let Some(p) = self.pdf.as_mut() else { return };
        let page = item.page.min(p.lay.tops.len().saturating_sub(1));
        let line = words.get(page).and_then(|pw| {
            let y = title_y(pw, &item.title)?;
            stack_rect(p, pw, page, [0.0, y, 0.0, y])
        });
        let top = p.lay.tops.get(page).copied().unwrap_or(0.0);
        p.scroll_to(line.map_or(top, |r| r[1] - 16.0));
        self.note = Some(item.title);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::super::select::tests::page;
    use super::title_y;

    #[test]
    fn heading_lines() {
        let p = page(&[
            (60.0, &[(50.0, "2.1"), (75.0, "Settling")]),
            (200.0, &[(50.0, "References")]),
        ]);
        assert_eq!(title_y(&p, "2.1 Settling"), Some(60.0));
        assert_eq!(title_y(&p, "References"), Some(200.0));
        assert_eq!(title_y(&p, "Nowhere"), None);
    }
}
