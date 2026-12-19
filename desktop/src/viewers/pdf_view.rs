//! The PDF viewer's gpui view: asks pdfium for the pages in sight (off the UI thread, nearest
//! first), keeps their renders, and draws them stacked on white paper; keys and the wheel move it.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    Bounds, Context, MouseButton, Pixels, RenderImage, ScrollWheelEvent, Window, canvas, div,
    prelude::*, px,
};
use image::Frame;

use super::cache::{Output, RenderCache, RenderKey};
use super::keys::Cmd;
use super::pdf::{Effect, Pdf};
use super::pdf_jump::Jump;
use super::pdf_text::Text;
use super::pdfium;
use crate::theme::Theme;

pub struct PdfView {
    pub(super) path: PathBuf,
    pub(super) pdf: Option<Pdf>,
    pub(super) cache: RenderCache<Arc<RenderImage>>,
    /// Bumped on every load: renders and words of an older file are stale.
    pub(super) epoch: u64,
    pub error: Option<String>,
    pub(super) text: Text,
    pub(super) paper: super::paper::Paper,
    /// A word for the header after a command ("copied 12 chars"), until the next.
    pub(super) note: Option<String>,
    /// Device px per logical px at the last frame.
    pub(super) scale: f32,
    /// The theme's ground and text as the recolour paints them.
    noir: ([u8; 3], [u8; 3]),
    pub(super) jump: Jump,
    /// The PDF's bookmarks, as last read.
    pub(super) outline: Vec<super::pdfium::OutlineItem>,
}

impl PdfView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut v = PdfView {
            path,
            pdf: None,
            cache: RenderCache::default(),
            epoch: 0,
            error: None,
            text: Text::default(),
            paper: Default::default(),
            note: None,
            scale: 1.0,
            noir: ([0; 3], [255; 3]),
            jump: Jump::default(),
            outline: Vec::new(),
        };
        v.load(cx);
        v
    }

    /// `3/12` and the search; the error when the file won't open.
    pub fn label(&self) -> String {
        match (&self.pdf, &self.error) {
            (_, Some(e)) => e.clone(),
            (Some(p), None) if self.note.is_some() => {
                format!(
                    "{} · {}",
                    p.label(),
                    self.note.as_deref().unwrap_or_default()
                )
            }
            (Some(p), None) => p.label(),
            (None, None) => String::new(),
        }
    }

    /// Reads the file again (it changed), keeping the place.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.epoch += 1;
        self.text_stale();
        self.read_outline(cx);
        let epoch = self.epoch;
        let answer = pdfium::sizes(&self.path);
        cx.spawn(async move |this, cx| {
            let sizes = answer
                .await
                .unwrap_or_else(|_| Err("pdfium stopped".into()));
            let _ = this.update(cx, |v, cx| {
                if v.epoch != epoch {
                    return;
                }
                match (sizes, v.pdf.as_mut()) {
                    (Ok(s), Some(p)) => p.reloaded(s),
                    (Ok(s), None) => v.pdf = Some(Pdf::new(s)),
                    (Err(e), _) => v.error = Some(e),
                }
                v.search_paper(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn command(&mut self, cmd: &Cmd, cx: &mut Context<Self>) {
        self.note = None;
        if *cmd == Cmd::Recolor {
            super::recolor::toggle();
            return cx.notify();
        }
        if self.reading_command(cmd, cx) {
            return cx.notify();
        }
        if matches!(
            cmd,
            Cmd::Goto(_) | Cmd::Top | Cmd::Bottom | Cmd::SearchNext(_)
        ) {
            self.remember();
        }
        let Some(pdf) = self.pdf.as_mut() else {
            return;
        };
        match pdf.apply(cmd) {
            Effect::None => {}
            Effect::Reload => self.load(cx),
            Effect::Find { query, backward } => self.find(query, backward, cx),
        }
        cx.notify();
    }

    fn find(&mut self, query: String, backward: bool, cx: &mut Context<Self>) {
        let answer = pdfium::find(&self.path, query.clone());
        cx.spawn(async move |this, cx| {
            let hits = answer.await.ok().and_then(Result::ok).unwrap_or_default();
            let _ = this.update(cx, |v, cx| {
                if let Some(p) = v.pdf.as_mut() {
                    p.found(query, hits, backward);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn fit(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.text.origin = bounds.origin;
        let view = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        if let Some(p) = self.pdf.as_mut().filter(|p| p.view() != view) {
            p.set_view(view);
            self.search_paper(cx);
            cx.notify();
        }
    }

    fn on_wheel(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.pdf.as_mut() {
            let d = ev.delta.pixel_delta(px(20.0));
            p.wheel(f32::from(d.x), f32::from(d.y));
            cx.notify();
        }
    }

    /// Asks for the renders the view lacks and lets far ones go.
    fn plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &self.pdf else { return };
        let key = RenderKey::new(self.epoch, p.lay.width, self.scale, p.rot);
        let key = key.recoloured(super::recolor::on().then_some(self.noir));
        let mut visible = p.lay.visible(p.y, p.view().1, 2);
        if let Some(peek) = self.peek_pages() {
            visible = visible.start.min(peek.start)..visible.end.max(peek.end);
        }
        let outputs = self.cache.plan(key, visible, p.page());
        for out in outputs {
            match out {
                Output::Release(img) => cx.drop_image(img, Some(window)),
                Output::Render { page, key } => self.render(page, key, cx),
            }
        }
    }

    fn render(&mut self, page: usize, key: RenderKey, cx: &mut Context<Self>) {
        let answer = pdfium::render(&self.path, page, key.width, key.rotation, key.recolor);
        cx.spawn(async move |this, cx| {
            let done = answer.await.ok().and_then(Result::ok);
            let _ = this.update(cx, |v, cx| {
                let Some(bgra) = done else {
                    return v.cache.failed(page);
                };
                let img = Arc::new(RenderImage::new(vec![Frame::new(bgra.image)]));
                let current = v.current_key();
                for out in v.cache.rendered(page, key, img, current) {
                    if let Output::Release(old) = out {
                        cx.drop_image(old, None);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The key a render made now would have; the scale is the last frame's.
    fn current_key(&self) -> RenderKey {
        let (width, rot) = self
            .pdf
            .as_ref()
            .map_or((0.0, Default::default()), |p| (p.lay.width, p.rot));
        let key = RenderKey::new(self.epoch, width, self.scale, rot);
        key.recoloured(super::recolor::on().then_some(self.noir))
    }
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.scale = window.scale_factor();
        let theme = Theme::current(window);
        self.noir = (
            super::recolor::bgr(theme.bg),
            super::recolor::bgr(theme.text),
        );
        self.plan(window, cx);
        let this = cx.entity();
        let measure = canvas(
            move |bounds, _, cx| cx.defer(move |cx| this.update(cx, |v, cx| v.fit(bounds, cx))),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .id("pdf")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(theme.bg)
            .on_scroll_wheel(cx.listener(Self::on_wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_press))
            .on_mouse_move(cx.listener(Self::on_drag))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_release))
            .child(measure)
            .children(self.draw(&theme))
    }
}
