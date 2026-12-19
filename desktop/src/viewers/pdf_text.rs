//! The PDF viewer's text: its pages' words read once when first needed, and selecting them with
//! the mouse (a drag, a double click the word, a triple click the line), `y` / `Ctrl-c` copying
//! the selection, as iter-864's viewer did.

use std::sync::Arc;

use gpui::{
    ClipboardItem, Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Window,
};

use super::pdf::Pdf;
use super::pdf_view::PdfView;
use super::pdfium;
use super::select::{self, At};
use super::words::PageWords;
use crate::browser::events::ToAgent;

/// A press on the pages: where (view px), its word, the click count, and whether it moved.
#[derive(Clone, Copy, Debug)]
struct Press {
    x: f32,
    y: f32,
    at: Option<At>,
    count: usize,
    dragged: bool,
}

/// What the viewer knows of its pages' text.
#[derive(Default)]
pub struct Text {
    /// Every page's words, once read (for the file as last loaded).
    pub words: Option<Arc<Vec<PageWords>>>,
    reading: bool,
    /// Commands waiting for the words.
    pub waiting: Vec<super::keys::Cmd>,
    pub sel: Option<(At, At)>,
    press: Option<Press>,
    /// The view's top left in the window.
    pub origin: Point<Pixels>,
}

/// A point of the view (px from its top left) as (page, points on it); none on a turned page.
pub fn page_point(p: &Pdf, words: &[PageWords], x: f32, y: f32) -> Option<(usize, f32, f32)> {
    if p.lay.tops.is_empty() || !p.rot.0.is_multiple_of(360) {
        return None;
    }
    let dy = p.y + y;
    let pg = p.lay.page_at(dy);
    let pw = words.get(pg)?;
    let fx = (x - p.left()) / p.lay.width.max(1.0);
    let fy = (dy - p.lay.tops[pg]) / p.lay.heights[pg].max(1.0);
    Some((pg, fx * pw.w, fy * pw.h))
}

impl PdfView {
    /// The words, or `None` while they are read (asked for here, once); `cmd` runs again when
    /// they arrive.
    pub fn words_or_wait(
        &mut self,
        cmd: Option<super::keys::Cmd>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Vec<PageWords>>> {
        if let Some(w) = &self.text.words {
            return Some(w.clone());
        }
        self.text.waiting.extend(cmd);
        if !std::mem::replace(&mut self.text.reading, true) {
            let answer = pdfium::words(&self.path);
            let epoch = self.epoch;
            cx.spawn(async move |this, cx| {
                let words = answer.await.ok().and_then(Result::ok).unwrap_or_default();
                let _ = this.update(cx, |v, cx| v.words_read(epoch, words, cx));
            })
            .detach();
        }
        None
    }

    fn words_read(&mut self, epoch: u64, words: Vec<PageWords>, cx: &mut Context<Self>) {
        if epoch != self.epoch {
            return;
        }
        self.text.reading = false;
        self.text.words = Some(Arc::new(words));
        self.search_paper(cx);
        for cmd in std::mem::take(&mut self.text.waiting) {
            self.command(&cmd, cx);
        }
        cx.notify();
    }

    /// The file was read again: its words are stale.
    pub fn text_stale(&mut self) {
        self.text.words = None;
        self.text.reading = false;
        self.text.sel = None;
    }

    fn view_xy(&self, pos: Point<Pixels>) -> (f32, f32) {
        let d = pos - self.text.origin;
        (f32::from(d.x), f32::from(d.y))
    }

    fn word_at(&self, x: f32, y: f32) -> Option<At> {
        let (p, words) = (self.pdf.as_ref()?, self.text.words.as_ref()?);
        let (pg, px, py) = page_point(p, words, x, y)?;
        Some((pg, select::word_at(words.get(pg)?, px, py)?))
    }

    pub fn on_press(&mut self, ev: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.button != MouseButton::Left {
            return;
        }
        let (x, y) = self.view_xy(ev.position);
        let words = self.words_or_wait(None, cx);
        let at = self.word_at(x, y);
        let line = |w: At| {
            let ends = select::line_ends(words.as_ref()?.get(w.0)?, w.1)?;
            Some(((w.0, ends.0), (w.0, ends.1)))
        };
        let sel = match (ev.click_count, at) {
            (2, Some(w)) => Some((w, w)),
            (n, Some(w)) if n >= 3 => line(w),
            _ => None,
        };
        if sel.is_some() {
            self.text.sel = sel;
        }
        let count = ev.click_count;
        self.text.press = Some(Press {
            x,
            y,
            at,
            count,
            dragged: false,
        });
        cx.notify();
    }

    pub fn on_drag(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(pr) = self
            .text
            .press
            .filter(|_| ev.pressed_button == Some(MouseButton::Left))
        else {
            return;
        };
        let (x, y) = self.view_xy(ev.position);
        if !pr.dragged && (x - pr.x).abs() + (y - pr.y).abs() < 4.0 {
            return;
        }
        let head = self.word_at(x, y);
        // a double or triple click's drag keeps its word or line as the anchor
        let anchor = match pr.count {
            1 => pr.at.or_else(|| self.word_at(pr.x, pr.y)),
            _ => self.text.sel.map(|s| s.0),
        };
        if let Some(press) = &mut self.text.press {
            press.dragged = true;
        }
        if let (Some(a), Some(h)) = (anchor, head)
            && self.text.sel != Some((a, h))
        {
            self.text.sel = Some((a, h));
            cx.notify();
        }
    }

    /// The button up: a plain click (no drag) clears the selection.
    pub fn on_release(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(pr) = self.text.press.take() else {
            return;
        };
        if !pr.dragged && pr.count == 1 {
            self.text.sel = None;
            if self.paper.path.is_some()
                && let Some(at) = pr.at.or_else(|| self.word_at(pr.x, pr.y))
            {
                self.paper.pending = Some(super::paper::Search::Inverse(Some(at)));
                self.search_paper(cx);
            }
        }
        cx.notify();
    }

    /// `y` / `Ctrl-c`: the selection's text to the clipboard.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let text = match (self.text.sel, &self.text.words) {
            (Some((a, b)), Some(w)) => select::text(w, a, b),
            _ => String::new(),
        };
        if text.is_empty() {
            self.note = Some("nothing selected".into());
            return;
        }
        self.note = Some(format!("copied {} chars", text.chars().count()));
        crate::clip::write(ClipboardItem::new_string(text), cx);
    }

    /// The selection's boxes on page `i`, as fractions of the unturned page.
    pub fn sel_boxes(&self, i: usize) -> Vec<[f32; 4]> {
        let (Some((a, b)), Some(words)) = (self.text.sel, &self.text.words) else {
            return Vec::new();
        };
        let Some(pw) = words.get(i) else {
            return Vec::new();
        };
        let rects = select::rects(pw, i, a, b).into_iter();
        rects.map(|r| pw.frac(r)).collect()
    }

    /// `ga`: the ruler's line, else the selection, else the current page's text, cut to
    /// `CONTEXT_MAX` chars, as a card named `file:page` for the window's agent (iter-864's).
    pub fn send_to_agent(&mut self, cx: &mut Context<Self>) {
        let Some(words) = self.words_or_wait(Some(super::keys::Cmd::Context), cx) else {
            return;
        };
        let Some(p) = &self.pdf else { return };
        let ruler = self.jump.ruler.and_then(|(pg, li)| {
            let (pw, l) = words.get(pg).and_then(|pw| Some((pw, pw.lines.get(li)?)))?;
            let ws = pw.words[l.words.clone()].iter().map(|w| w.text.as_str());
            Some((pg, ws.collect::<Vec<_>>().join(" ")))
        });
        let sel = self
            .text
            .sel
            .map(|(a, b)| (a.0.min(b.0), select::text(&words, a, b)));
        let page = || {
            (
                p.page(),
                words.get(p.page()).map(PageWords::text).unwrap_or_default(),
            )
        };
        let (pg, text) = ruler.or(sel).unwrap_or_else(page);
        let at = format!("{}:{}", self.path.display(), pg + 1);
        cx.emit(ToAgent {
            at,
            text: excerpt(&text, CONTEXT_MAX),
        });
    }
}

/// How much text `ga` hands over, as iter-864's.
const CONTEXT_MAX: usize = 1500;

impl gpui::EventEmitter<ToAgent> for PdfView {}

/// `text` tidied (no form feeds, trailing blanks or runs of empty lines) and cut to at most `max`
/// chars at a line (else word) boundary, with "…".
pub fn excerpt(text: &str, max: usize) -> String {
    let mut lines: Vec<&str> = Vec::new();
    let blank = |c: char| c.is_whitespace() || c == '\u{c}';
    for l in text.split('\n').map(|l| l.trim_end_matches(blank)) {
        if l.trim().is_empty() && lines.last().is_none_or(|p| p.trim().is_empty()) {
            continue;
        }
        lines.push(l);
    }
    let s = lines.join("\n");
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    let half = cut.len() / 2;
    let line = cut.rfind('\n').filter(|&i| i >= half);
    let at = line.or_else(|| cut.rfind(' ').filter(|&i| i >= half));
    format!("{}…", cut[..at.unwrap_or(cut.len())].trim_end())
}
