//! The PDF viewer's reading jumps, as iter-864's: `f` labels the references in view, a label
//! peeks its target in a strip at the bottom, Enter / `gd` goes there (flashing the target),
//! `Ctrl-o` / `Tab` walk the jumplist, and `gr` lays a reading ruler on a text line that `j` /
//! `k` move by line.

use std::time::Duration;

use gpui::Context;

use super::keys::Cmd;
use super::layout::Anchor;
use super::pdf::Pdf;
use super::pdf_view::PdfView;
use super::refs::{self, Hint, RefKind, Target};
use super::words::PageWords;

/// How long a jump's target stays lit.
const FLASH: Duration = Duration::from_millis(1600);

/// A peeked target.
#[derive(Clone, Debug)]
pub struct Peek {
    pub kind: RefKind,
    pub num: String,
    pub target: Target,
}

#[derive(Default)]
pub struct Jump {
    pub hints: Vec<Hint>,
    pub typed: String,
    pub peek: Option<Peek>,
    /// vim's jumplist and where in it the view is.
    list: Vec<Anchor>,
    at: usize,
    /// The ruler's (page, line).
    pub ruler: Option<(usize, usize)>,
    /// A target lit for a moment: its page, its box in points, and which flash it is.
    pub flash: Option<(usize, [f32; 4], u64)>,
}

/// The peek strip's height in a view `vh` tall.
pub fn peek_h(vh: f32) -> f32 {
    (vh * 0.42).clamp(160.0, 460.0).min(vh)
}

/// A box in points on page `pg` as stack px: (left from the pages' left, top, right, bottom).
pub fn stack_rect(p: &Pdf, pw: &PageWords, pg: usize, r: [f32; 4]) -> Option<[f32; 4]> {
    let (top, h) = (*p.lay.tops.get(pg)?, *p.lay.heights.get(pg)?);
    let (kx, ky) = (p.lay.width / pw.w.max(1.0), h / pw.h.max(1.0));
    Some([r[0] * kx, top + r[1] * ky, r[2] * kx, top + r[3] * ky])
}

/// Where the peek strip's view starts in the stack for this target.
pub fn peek_top(p: &Pdf, pw: &PageWords, pk: &Peek) -> Option<f32> {
    let r = stack_rect(p, pw, pk.target.page, pk.target.rect)?;
    let h = peek_h(p.view().1);
    let y = match pk.kind {
        RefKind::Figure => r[3] - h * 0.86,
        RefKind::Table => (r[1] + r[3]) / 2.0 - h * 0.5,
        _ => r[1] - h * 0.22,
    };
    Some(y.clamp(0.0, (p.lay.total - h).max(0.0)))
}

impl Jump {
    /// Esc: the innermost thing first (the peek, the labels, a flash); false if none.
    pub fn clear(&mut self) -> bool {
        if self.peek.take().is_some() || self.flash.take().is_some() {
            return true;
        }
        !std::mem::take(&mut self.hints).is_empty()
    }

    /// Remembers where the view is before a jump (a jump from the middle of the list drops the
    /// entries after it).
    fn push(&mut self, p: &Pdf) {
        let a = p.lay.anchor(p.y);
        self.list.truncate(self.at);
        if self.list.last() != Some(&a) {
            self.list.push(a);
        }
        self.at = self.list.len();
    }

    /// `Ctrl-o` (back) / `Tab` (forward): the view's new top, none at either end.
    fn walk(&mut self, p: &Pdf, back: bool) -> Option<f32> {
        if back {
            if self.at == 0 {
                return None;
            }
            if self.at == self.list.len() {
                // keep "now" so Tab comes back here
                self.list.push(p.lay.anchor(p.y));
            }
            self.at -= 1;
        } else {
            if self.at + 1 >= self.list.len() {
                return None;
            }
            self.at += 1;
        }
        Some(p.lay.at_anchor(self.list[self.at]))
    }
}

impl PdfView {
    /// The commands on the pages' text (copy, labels, peek, jumps, ruler); false for the rest.
    pub fn reading_command(&mut self, cmd: &Cmd, cx: &mut Context<Self>) -> bool {
        match cmd {
            Cmd::Copy => self.copy(cx),
            Cmd::Clear => return self.text.sel.take().is_some() || self.jump.clear(),
            Cmd::Hints => self.hints_on(cx),
            Cmd::Enter if self.jump.peek.is_none() && self.paper.path.is_some() => {
                self.paper.pending = Some(super::paper::Search::Inverse(None));
                self.search_paper(cx);
            }
            Cmd::Enter | Cmd::PeekJump => self.peek_jump(cx),
            Cmd::JumpBack => self.jump_walk(true),
            Cmd::JumpFwd => self.jump_walk(false),
            Cmd::Ruler => self.ruler_toggle(cx),
            Cmd::Context => self.send_to_agent(cx),
            Cmd::Outline(i) => self.outline_jump(*i, cx),
            Cmd::Scroll(n) => return self.ruler_move(n.round() as i32),
            _ => return false,
        }
        true
    }

    /// `f`: labels on the references in view that resolve.
    pub fn hints_on(&mut self, cx: &mut Context<Self>) {
        let Some(words) = self.words_or_wait(Some(Cmd::Hints), cx) else {
            return;
        };
        let Some(p) = &self.pdf else { return };
        let (y, vh) = (p.y, p.view().1);
        let shown = |pg: usize, r: [f32; 4]| {
            let r = words.get(pg).and_then(|pw| stack_rect(p, pw, pg, r));
            r.is_some_and(|r| r[1] >= y - 2.0 && r[3] <= y + vh + 2.0)
        };
        let hints = refs::hints(&words, p.lay.visible(y, vh, 0), shown);
        self.jump.peek = None;
        self.jump.typed.clear();
        if hints.is_empty() {
            self.note = Some("no references on screen".into());
        }
        self.jump.hints = hints;
    }

    /// A key while the labels show: letters narrow them, a whole label peeks its target,
    /// Backspace takes a letter back, anything else drops them. False when no labels show.
    pub fn hint_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let j = &mut self.jump;
        if j.hints.is_empty() {
            return false;
        }
        let letter = key.len() == 1 && key.chars().all(|c| c.is_ascii_alphabetic());
        match key {
            "<BS>" if !j.typed.is_empty() => {
                j.typed.pop();
            }
            _ if letter => {
                j.typed.push_str(&key.to_ascii_lowercase());
                if let Some(h) = j.hints.iter().find(|h| h.label == j.typed).cloned() {
                    j.hints.clear();
                    j.peek = Some(Peek {
                        kind: h.at.kind,
                        num: h.at.num,
                        target: h.target,
                    });
                } else if !j.hints.iter().any(|h| h.label.starts_with(&j.typed)) {
                    j.hints.clear();
                }
            }
            _ => j.hints.clear(),
        }
        cx.notify();
        true
    }

    /// Enter / `gd` on a peek: there, remembered in the jumplist, the target lit a moment.
    pub fn peek_jump(&mut self, cx: &mut Context<Self>) {
        let (Some(pk), Some(words)) = (self.jump.peek.take(), self.text.words.clone()) else {
            return;
        };
        let Some(p) = self.pdf.as_mut() else { return };
        let Some(pw) = words.get(pk.target.page) else {
            return;
        };
        let Some(r) = stack_rect(p, pw, pk.target.page, pk.target.rect) else {
            return;
        };
        let vh = p.view().1;
        let y = match pk.kind {
            RefKind::Figure => r[3] - vh * 0.72,
            _ => r[1] - vh * 0.3,
        };
        self.jump.push(p);
        p.scroll_to(y);
        self.flash(pk.target.page, pk.target.rect, cx);
    }

    pub(super) fn flash(&mut self, page: usize, rect: [f32; 4], cx: &mut Context<Self>) {
        let n = self.jump.flash.map_or(1, |f| f.2 + 1);
        self.jump.flash = Some((page, rect, n));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = this.update(cx, |v, cx| {
                if v.jump.flash.is_some_and(|f| f.2 == n) {
                    v.jump.flash = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// `Ctrl-o` / `Tab`.
    pub fn jump_walk(&mut self, back: bool) {
        let Some(p) = self.pdf.as_mut() else { return };
        match self.jump.walk(p, back) {
            Some(y) => p.scroll_to(y),
            None if back => self.note = Some("at the oldest jump".into()),
            None => self.note = Some("at the newest jump".into()),
        }
    }

    /// A jump the viewer makes itself (a search hit, a page number): remembered first.
    pub fn remember(&mut self) {
        if let Some(p) = &self.pdf {
            self.jump.push(p);
        }
    }
}
