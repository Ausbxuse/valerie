//! The video viewer's gpui view: opens paused on its first frame; playing, ffmpeg's frames are
//! shown on time by mpv's clock (the wall clock without sound). Paused, nothing runs: ffmpeg has
//! ended and mpv is paused.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    Bounds, Context, ObjectFit, Pixels, RenderImage, Task, Window, canvas, div, img, prelude::*, px,
};
use image::{Frame, RgbaImage};

use super::ffmpeg;
use super::fit::{decode_size, video_fit};
use super::image_view::STAGE_DARK;
use super::keys::Cmd;
use super::mpv::Mpv;
use super::playback::{Do, Playback};
use super::subs::{self, Subs};
use super::video::VideoInfo;
use super::video_play::{Pacer, show_frames};
use crate::theme::{Theme, hex, size as sz};

pub struct VideoView {
    path: PathBuf,
    info: Option<VideoInfo>,
    play: Option<Playback>,
    frame: Option<Arc<RenderImage>>,
    pub error: Option<String>,
    audio: Option<Mpv>,
    /// The frames being decoded and shown; dropping it ends ffmpeg.
    decode: Option<Task<()>>,
    view: (f32, f32),
    scale: f32,
    /// The sidecar's cues, and whether `s` shows them (on at first).
    subs: Option<Subs>,
    subs_on: bool,
}

impl VideoView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let side = path.clone();
        let job = cx.background_spawn(async move { subs::load(&side) });
        cx.spawn(async move |this, cx| {
            let found = job.await;
            let _ = this.update(cx, |v, cx| (v.subs = found, cx.notify()));
        })
        .detach();
        let probed = path.clone();
        let job = cx.background_spawn(async move { ffmpeg::probe(&probed) });
        cx.spawn(async move |this, cx| {
            let info = job.await;
            let _ = this.update(cx, |v, cx| {
                match info {
                    Ok(i) => {
                        v.play = Some(Playback::new(i.duration));
                        v.info = Some(i);
                        v.run(vec![Do::Still(0.0)], cx);
                    }
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        VideoView {
            path,
            info: None,
            play: None,
            frame: None,
            error: None,
            audio: None,
            decode: None,
            view: (0.0, 0.0),
            scale: 1.0,
            subs: None,
            subs_on: true,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn label(&self) -> String {
        match (&self.error, &self.play) {
            (Some(e), _) => e.clone(),
            (None, Some(p)) => p.label(),
            (None, None) => String::new(),
        }
    }

    pub fn command(&mut self, cmd: &Cmd, cx: &mut Context<Self>) {
        if *cmd == Cmd::Subs {
            self.subs_on = !self.subs_on;
            return cx.notify();
        }
        let Some(play) = self.play.as_mut() else {
            return;
        };
        let todo = play.apply(cmd);
        self.run(todo, cx);
        cx.notify();
    }

    fn run(&mut self, todo: Vec<Do>, cx: &mut Context<Self>) {
        for d in todo {
            match d {
                Do::Play(t) => self.start(t, cx),
                Do::Stop => {
                    self.decode = None;
                    if let Some(m) = self.audio.as_mut() {
                        m.pause();
                    }
                }
                Do::Still(t) => self.still(t, cx),
                Do::Volume(v) => {
                    if let Some(m) = self.audio.as_mut() {
                        m.set_volume(v);
                    }
                }
            }
        }
    }

    /// The frames' size: the shown size in device px.
    fn size(&self) -> Option<(u32, u32)> {
        let info = self.info.as_ref()?;
        (self.view.0 > 1.0).then(|| decode_size(info.size, self.view, self.scale))
    }

    fn still(&mut self, t: f64, cx: &mut Context<Self>) {
        self.decode = None;
        let Some(size) = self.size() else { return };
        let path = self.path.clone();
        let job = cx.background_spawn(async move { ffmpeg::still(&path, t, size) });
        cx.spawn(async move |this, cx| {
            let frame = job.await;
            let _ = this.update(cx, |v, cx| match frame {
                Ok(buf) => v.show(buf, size, t, cx),
                Err(e) => v.error = Some(e),
            });
        })
        .detach();
    }

    fn start(&mut self, t: f64, cx: &mut Context<Self>) {
        self.decode = None;
        let (Some(size), Some(info), Some(play)) = (self.size(), &self.info, &self.play) else {
            return;
        };
        let (fps, speed, volume, sound) = (info.fps, play.speed, play.volume, info.audio);
        let frames = match ffmpeg::frames(&self.path, t, size) {
            Ok(f) => f,
            Err(e) => return self.error = Some(e),
        };
        if sound && self.audio.as_ref().is_none_or(|m| m.clock.dead()) {
            self.audio = Mpv::spawn(&self.path, volume).ok();
        }
        let clock = self.audio.as_mut().map(|m| {
            m.play_from(t, speed);
            m.clock.clone()
        });
        let pacer = Pacer::new(clock, speed, fps, cx.background_executor().clone());
        self.decode = Some(cx.spawn(async move |this, cx| {
            show_frames(this, cx, frames, pacer, t, fps, size).await;
        }));
    }

    pub(super) fn show(
        &mut self,
        buf: Vec<u8>,
        (w, h): (u32, u32),
        t: f64,
        cx: &mut Context<Self>,
    ) {
        let Some(im) = RgbaImage::from_raw(w, h, buf) else {
            return;
        };
        let im = Arc::new(RenderImage::new(vec![Frame::new(im)]));
        if let Some(old) = self.frame.replace(im) {
            cx.drop_image(old, None);
        }
        if let Some(p) = self.play.as_mut() {
            p.pos = t;
        }
        cx.notify();
    }

    pub(super) fn ended(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.play.as_mut() {
            let todo = p.ended();
            self.run(todo, cx);
        }
        cx.notify();
    }

    /// A new view size or scale: frames at the new size from where it is.
    fn fit(&mut self, bounds: Bounds<Pixels>, scale: f32, cx: &mut Context<Self>) {
        let view = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        if (view, scale) != (self.view, self.scale) {
            (self.view, self.scale) = (view, scale);
            if let Some(todo) = self.play.as_ref().map(Playback::restart) {
                self.run(todo, cx);
            }
        }
    }
}

impl Render for VideoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        let stage = if theme.dark {
            hex(STAGE_DARK, 1.0)
        } else {
            theme.bg
        };
        let (this, scale) = (cx.entity(), window.scale_factor());
        let measure = canvas(
            move |b, _, cx| cx.defer(move |cx| this.update(cx, |v, cx| v.fit(b, scale, cx))),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let picture = self
            .frame
            .as_ref()
            .zip(self.info.as_ref())
            .map(|(f, info)| {
                let (w, h) = video_fit(info.size, self.view);
                let (x, y) = ((self.view.0 - w) / 2.0, (self.view.1 - h) / 2.0);
                let at = img(f.clone()).absolute().left(px(x)).top(px(y));
                at.w(px(w)).h(px(h)).object_fit(ObjectFit::Fill)
            });
        let played = self.play.as_ref().zip(self.info.as_ref());
        let share = played.map_or(0.0, |(p, i)| (p.pos / i.duration.max(0.001)) as f32);
        let track = div().absolute().left_0().bottom_0().h(px(3.0)).w_full();
        let track = track.bg(theme.line).child(
            div()
                .h_full()
                .w(gpui::relative(share.clamp(0.0, 1.0)))
                .bg(theme.accent),
        );
        div()
            .id("video")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(stage)
            .child(measure)
            .children(picture)
            .children(self.cue())
            .child(track)
    }
}

impl VideoView {
    /// The cue at this time over the picture's lower edge: white on a dim backing in either
    /// theme (it sits on video), at the reading size, as iter-864's.
    fn cue(&self) -> Option<gpui::Div> {
        let pos = self.play.as_ref()?.pos;
        let cue = self.subs.as_ref().filter(|_| self.subs_on)?.at(pos)?;
        let (w, h) = video_fit(self.info.as_ref()?.size, self.view);
        let (x, y) = ((self.view.0 - w) / 2.0, (self.view.1 - h) / 2.0);
        let lift = (h * 0.05).max(sz::cp(8.0));
        let italic = |i: usize| {
            let ranges = cue.italic.get(i).cloned().unwrap_or_default();
            let style = gpui::HighlightStyle {
                font_style: Some(gpui::FontStyle::Italic),
                ..Default::default()
            };
            ranges.into_iter().map(move |r| (r, style))
        };
        let line = |(i, l): (usize, &str)| {
            div().child(gpui::StyledText::new(l.to_string()).with_highlights(italic(i)))
        };
        let lines = cue.text.lines().enumerate().map(line);
        let backing = div()
            .max_w(px(w * 0.9))
            .px(px(sz::cp(6.0)))
            .py(px(sz::cp(2.0)))
            .rounded(px(sz::CHIP_RADIUS()))
            .bg(gpui::black().opacity(0.55))
            .text_color(gpui::white())
            .font_family(crate::fonts::SANS)
            .text_size(px(sz::REPLY_FONT()))
            .flex()
            .flex_col()
            .items_center()
            .children(lines);
        let row = div().absolute().left(px(x)).w(px(w));
        let row = row.bottom(px(self.view.1 - (y + h) + lift));
        Some(row.flex().justify_center().child(backing))
    }
}
