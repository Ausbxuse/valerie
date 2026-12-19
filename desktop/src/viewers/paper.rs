//! Space-v locates the source cursor in a side PDF. Enter or a click returns to the source.
use super::pdf_jump::stack_rect;
use super::pdf_view::PdfView;
use super::prose::{tex_tokens, typst_tokens};
use super::sync::{forward, inverse, pdf_tokens};
use gpui::{AppContext, Context, EventEmitter};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct SourcePosition(pub u32, pub u32);

impl EventEmitter<SourcePosition> for PdfView {}

#[derive(Default)]
pub struct Paper {
    pub path: Option<PathBuf>,
    pub pending: Option<Search>,
    generation: u64,
}

pub enum Search {
    Forward(String, usize, usize),
    Inverse(Option<(usize, usize)>),
}

enum Target {
    Word(usize, usize),
    Source(SourcePosition),
}

impl PdfView {
    pub(super) fn search_paper(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.paper.path.clone() else {
            return;
        };
        if self.paper.pending.is_none()
            || !self.pdf.as_ref().is_some_and(|p| !p.lay.tops.is_empty())
        {
            return;
        }
        let Some(words) = self.words_or_wait(None, cx) else {
            return;
        };
        let Some(search) = self.paper.pending.take() else {
            return;
        };
        let reading = self.reading_word(&words);
        let epoch = self.epoch;
        self.paper.generation += 1;
        let generation = self.paper.generation;
        let find = cx.background_spawn(async move {
            let pdf = pdf_tokens(&words);
            let tokens = |s: &str| {
                if path.extension().is_some_and(|ext| ext == "tex") {
                    tex_tokens(s)
                } else {
                    typst_tokens(s)
                }
            };
            match search {
                Search::Forward(src, line, col) => {
                    let (_, _, k) = forward(&pdf, &tokens(&src), line, col, None)?;
                    Some(Target::Word(pdf[k].page, pdf[k].word))
                }
                Search::Inverse(at) => {
                    let (pg, word) = at.or(reading)?;
                    let index = pdf.iter().position(|t| (t.page, t.word) >= (pg, word))?;
                    let src = std::fs::read_to_string(&path).ok()?;
                    let (line, col, _) = inverse(&pdf, &tokens(&src), index)?;
                    Some(Target::Source(SourcePosition(
                        line as u32 + 1,
                        col as u32 + 1,
                    )))
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let target = find.await;
            let _ = this.update(cx, |v, cx| {
                if v.epoch == epoch && v.paper.generation == generation {
                    match target {
                        Some(Target::Source(pos)) => cx.emit(pos),
                        Some(Target::Word(pg, i)) => v.show_word(pg, i, cx),
                        None => v.note = Some("no matching prose".into()),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn reading_word(&self, words: &[super::words::PageWords]) -> Option<(usize, usize)> {
        let p = self.pdf.as_ref()?;
        let (pg, line) = self.jump.ruler.or_else(|| {
            let y = p.y + p.view().1 * 0.25;
            let pg = p.lay.page_at(y);
            let offset = (y - p.lay.tops.get(pg)?) / p.lay.heights.get(pg)?;
            let page = words.get(pg)?;
            Some((pg, super::pdf_ruler::line_at(page, offset * page.h)?))
        })?;
        Some((pg, words.get(pg)?.lines.get(line)?.words.start))
    }

    fn show_word(&mut self, pg: usize, i: usize, cx: &mut Context<Self>) {
        let Some(p) = self.pdf.as_mut() else { return };
        let Some(page) = self.text.words.as_ref().and_then(|w| w.get(pg)) else {
            return;
        };
        let rect = page.words[i].r;
        if let Some(r) = stack_rect(p, page, pg, rect) {
            p.scroll_to(r[1] - p.view().1 * 0.35);
            self.flash(pg, rect, cx);
            self.note = Some(format!("source · page {}", pg + 1));
        }
    }
}
