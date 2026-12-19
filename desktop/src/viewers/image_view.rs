//! The picture viewer's gpui view: decodes off the UI thread, draws the picture fitted on a dark
//! stage, zooms and pans by keys and the wheel, and steps through its folder with `n` / `p`.

use std::path::{Path, PathBuf};

use gpui::{
    Bounds, Context, ObjectFit, Pixels, ScrollWheelEvent, Window, canvas, div, img, prelude::*, px,
};

use super::fit::ImageZoom;
use super::folder;
use super::keys::Cmd;
use super::kind::{self, Kind};
use super::picture::{self, Picture};
use crate::theme::{Theme, hex};

/// The stage under a picture or video in the dark theme (the light theme's is its ground).
pub const STAGE_DARK: u32 = 0x080808;

pub struct ImageView {
    path: PathBuf,
    shown: Option<Picture>,
    pub error: Option<String>,
    zoom: ImageZoom,
    view: (f32, f32),
}

impl ImageView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut v = ImageView {
            path,
            shown: None,
            error: None,
            zoom: ImageZoom::default(),
            view: (0.0, 0.0),
        };
        v.load(cx);
        v
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `4000×3000 · 150%`, or why it didn't open.
    pub fn label(&self) -> String {
        if let Some(e) = &self.error {
            return e.clone();
        }
        let Some(p) = &self.shown else {
            return String::new();
        };
        let shown = super::fit::shown(p.size, self.view, self.zoom.zoom).0;
        let (w, h) = p.natural;
        let percent = 100.0 * shown / w.max(1) as f32;
        format!("{w}×{h} · {percent:.0}%")
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let svg = kind::of(&path) == Some(Kind::Svg);
        let job = cx.background_spawn(async move { picture::decode(&path, svg) });
        cx.spawn(async move |this, cx| {
            let decoded = job.await;
            let _ = this.update(cx, |v, cx| {
                match decoded {
                    Ok(p) => {
                        v.error = None;
                        if let Some(old) = v.shown.replace(p) {
                            cx.drop_image(old.image, None);
                        }
                    }
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn command(&mut self, cmd: &Cmd, cx: &mut Context<Self>) {
        match cmd {
            Cmd::File(n) => {
                if let Some(next) = folder::neighbour(&self.path, *n) {
                    self.path = next;
                    self.zoom = ImageZoom::default();
                    self.load(cx);
                }
            }
            Cmd::Reload => self.load(cx),
            _ => {
                let size = self.shown.as_ref().map_or((1, 1), |p| p.size);
                self.zoom.apply(cmd, size, self.view);
            }
        }
        cx.notify();
    }

    fn fit(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let view = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        if view != self.view {
            self.view = view;
            cx.notify();
        }
    }

    fn on_wheel(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &self.shown else { return };
        let dy = f32::from(ev.delta.pixel_delta(px(20.0)).y);
        self.zoom.wheel(dy, p.size, self.view);
        cx.notify();
    }
}

impl Render for ImageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        let stage = if theme.dark {
            hex(STAGE_DARK, 1.0)
        } else {
            theme.bg
        };
        let this = cx.entity();
        let measure = canvas(
            move |bounds, _, cx| cx.defer(move |cx| this.update(cx, |v, cx| v.fit(bounds, cx))),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let scale = window.scale_factor();
        let snap = |v: f32| (v * scale).round() / scale;
        let picture = self.shown.as_ref().map(|p| {
            let [x, y, w, h] = self.zoom.frame(p.size, self.view).map(snap);
            img(p.image.clone())
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Fill)
        });
        div()
            .id("image")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(stage)
            .on_scroll_wheel(cx.listener(Self::on_wheel))
            .child(measure)
            .children(picture)
    }
}
