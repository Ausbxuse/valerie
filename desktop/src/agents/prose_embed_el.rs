//! A note's or reply's video, recording and PDF embeds drawn as iter-864's (md/view/embeds.rs): a video's still with a play pill (its length) that opens it in the viewer; a recording's row (play or pause, its track, its clock) that plays it in place; a PDF's first page beside its page count, opening it in the viewer. A remote one's is made from its host's server (`GET /file`, a video read in ranges).

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, Bounds, Corners, Hsla, ObjectFit, Path as Shape, Pixels, Window, canvas, div,
    img, point, prelude::*, px,
};

use valerie_proto::routes;

use super::image::Media;
use crate::agents::attachments::lightbox::natural_fit;
use crate::agents::prose::Picture;
use crate::agents::prose::media::{Src, place};
use crate::fonts::MONO;
use crate::theme::Theme;
use crate::theme::size::{
    EMBED_GLYPH, EMBED_PAGE_W, EMBED_PILL, EMBED_RADIUS, PICTURE_MAX_H, REPLY_LINE, SMALL,
};
use crate::viewers::video::fmt_time;

#[path = "prose_embed.rs"]
mod made;
use made::{Embedded, Kind, kind, made};
#[path = "prose_sound.rs"]
mod sound;

/// Picture block `p` when it embeds a video, a recording or a PDF.
pub fn embed(p: &Picture, media: &Media, theme: &Theme, id: &str) -> Option<AnyElement> {
    let (kind, at) = (kind(&p.src)?, at(p, media)?);
    let id = format!("embed-{id}");
    Some(match kind {
        Kind::Video => video(at, theme, id),
        Kind::Audio => audio(at.src, theme, id),
        Kind::Pdf => pdf(at, theme, id),
    })
}

/// An embed's file: where it is read from (its path here, or its host's address for it) and
/// the path it is opened by (a remote window opens it on its host).
struct At {
    src: PathBuf,
    path: PathBuf,
}

/// A reply's thumbnail of a video or PDF (its still, as its embed's) and the path a click opens.
pub fn thumb(p: &Picture, media: &Media) -> Option<(gpui::Img, PathBuf)> {
    let kind = kind(&p.src).filter(|k| *k != Kind::Audio)?;
    let at = at(p, media)?;
    Some((still(&at.src, kind), at.path))
}

fn at(p: &Picture, media: &Media) -> Option<At> {
    let Some(Src::File(path)) = place(&p.src, media.dir.as_deref()) else {
        return None;
    };
    let src = match &media.host {
        Some(host) => remote(host, &path),
        None => path.clone(),
    };
    Some(At { src, path })
}

/// `path` on `host` as its server hands it out, for ffmpeg, mpv and the PDF's copy.
fn remote(host: &str, path: &Path) -> PathBuf {
    let route = routes::on(host, &routes::file(&path.to_string_lossy()));
    PathBuf::from(crate::client::url(&route))
}

/// Plays or pauses the recording at `path` (Enter on its line).
pub fn play(path: &Path) {
    let made = made(path, Kind::Audio).and_then(|m| m.label);
    sound::toggle(path, made.as_deref().and_then(parse_time));
}

/// The embed's picture, made when first laid out.
fn still(path: &Path, kind: Kind) -> gpui::Img {
    let key = (path.to_path_buf(), kind);
    img(move |w: &mut Window, cx: &mut App| w.use_asset::<Embedded>(&key, cx).flatten().map(Ok))
}

/// Opens `path` in its viewer on a click.
pub fn opens(el: gpui::Stateful<gpui::Div>, path: &Path) -> gpui::Stateful<gpui::Div> {
    let open = path.to_string_lossy().into_owned();
    el.cursor_pointer()
        .on_click(move |_, window, cx| crate::browser::links::open(&open, window, cx))
}

fn video(at: At, theme: &Theme, id: String) -> AnyElement {
    let made = made(&at.src, Kind::Video);
    let Some((w, h)) = made.as_ref().and_then(|m| m.size) else {
        return pending(&at, Kind::Video, theme);
    };
    let (w, h) = natural_fit(w, h, 1.0, f32::MAX, PICTURE_MAX_H());
    let pic = still(&at.src, Kind::Video)
        .size_full()
        .object_fit(ObjectFit::Contain);
    let label = made.and_then(|m| m.label).unwrap_or_default();
    let (pill_h, inset) = EMBED_PILL();
    let pill = div()
        .absolute()
        .left(px(inset))
        .bottom(px(inset))
        .h(px(pill_h))
        .pl(px(pill_h / 3.0))
        .pr(px(pill_h / 2.5))
        .flex()
        .items_center()
        .gap(px(pill_h / 4.0))
        .rounded(px(pill_h / 2.0))
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.55))
        .text_color(gpui::white())
        .font_family(MONO)
        .text_size(px(SMALL().0))
        .child(glyph(true, EMBED_GLYPH(), gpui::white()))
        .child(label);
    let frame = div()
        .id(id)
        .relative()
        .w(px(w))
        .max_w_full()
        .aspect_ratio(w / h)
        .rounded(px(EMBED_RADIUS()))
        .overflow_hidden()
        .child(pic)
        .when(h > pill_h * 2.0, |f| f.child(pill));
    let frame = opens(frame, &at.path);
    div()
        .flex()
        .justify_center()
        .child(frame)
        .into_any_element()
}

fn audio(path: PathBuf, theme: &Theme, id: String) -> AnyElement {
    let made = made(&path, Kind::Audio);
    let total = made.as_ref().and_then(|m| m.label.clone());
    let dur = total.as_deref().and_then(parse_time);
    let at = sound::at_time(&path);
    let label = match (at, &total) {
        (Some(t), Some(total)) => format!("{} / {total}", fmt_time(t)),
        (Some(t), None) => fmt_time(t),
        (None, total) => total.clone().unwrap_or_default(),
    };
    let done = at
        .zip(dur)
        .map(|(t, d)| (t / d.max(0.001)).clamp(0.0, 1.0) as f32);
    let (rule, fill) = (theme.text.opacity(0.2), theme.text_2);
    let key = (path.clone(), Kind::Audio);
    let track = canvas(
        move |_, window, cx| {
            // the length is made off the UI thread; a playing clock moves on
            let _ = window.use_asset::<Embedded>(&key, cx);
            sound::tick(window, cx);
        },
        move |b: Bounds<Pixels>, _, window, _| {
            let y = b.center().y - px(1.0);
            let line = |w: Pixels| Bounds::new(point(b.left(), y), gpui::size(w, px(2.0)));
            window.paint_quad(gpui::fill(line(b.size.width), rule));
            if let Some(k) = done {
                window.paint_quad(gpui::fill(line(b.size.width * k), fill));
            }
        },
    );
    let toggle = path.clone();
    div()
        .id(id)
        .h(px(REPLY_LINE()))
        .flex()
        .items_center()
        .gap(px(EMBED_GLYPH()))
        .cursor_pointer()
        .child(glyph(at.is_none(), EMBED_GLYPH(), theme.accent))
        .child(track.flex_1().h_full())
        .child(
            div()
                .font_family(MONO)
                .text_size(px(SMALL().0))
                .text_color(theme.text_3)
                .child(label),
        )
        .on_click(move |_, window, _| {
            play(&toggle);
            window.refresh();
        })
        .into_any_element()
}

fn pdf(at: At, theme: &Theme, id: String) -> AnyElement {
    let made = made(&at.src, Kind::Pdf);
    let Some((w, h)) = made.as_ref().and_then(|m| m.size) else {
        return pending(&at, Kind::Pdf, theme);
    };
    let page = div()
        .w(px(EMBED_PAGE_W()))
        .aspect_ratio(w / h)
        .rounded(px(2.0))
        .overflow_hidden()
        .border_1()
        .border_color(theme.text.opacity(0.12))
        .child(
            still(&at.src, Kind::Pdf)
                .size_full()
                .object_fit(ObjectFit::Contain),
        );
    let label = made.and_then(|m| m.label).unwrap_or_default();
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(EMBED_GLYPH()))
        .child(page)
        .child(
            div()
                .text_size(px(SMALL().0))
                .text_color(theme.text_3)
                .child(label),
        );
    opens(row, &at.path).into_any_element()
}

/// An embed whose picture is still being made: its file's name, dimmed, the picture laid out
/// unseen (so it is made; the view draws again once it is).
fn pending(at: &At, kind: Kind, theme: &Theme) -> AnyElement {
    let name = at
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    div()
        .relative()
        .text_color(theme.text_3)
        .child(name.unwrap_or_default())
        .child(still(&at.src, kind).absolute().size_0())
        .into_any_element()
}

/// A play triangle or two pause bars, `s` tall.
fn glyph(play: bool, s: f32, color: Hsla) -> AnyElement {
    let paint = move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        let (x, cy) = (b.left() / px(1.0), b.center().y / px(1.0));
        let at = |dx: f32, dy: f32| point(px(x + dx), px(cy + dy));
        if play {
            let mut path = Shape::new(at(0.0, -s / 2.0));
            path.line_to(at(s * 0.87, 0.0));
            path.line_to(at(0.0, s / 2.0));
            path.line_to(at(0.0, -s / 2.0));
            window.paint_path(path, color);
            return;
        }
        for dx in [0.0, s * 0.5] {
            let bar = Bounds::new(at(dx, -s / 2.0), gpui::size(px(s * 0.3), px(s)));
            window.paint_quad(gpui::fill(bar, color).corner_radii(Corners::all(px(1.0))));
        }
    };
    canvas(|_, _, _| (), paint)
        .w(px(s * 0.87))
        .h(px(s))
        .flex_none()
        .into_any_element()
}

/// `1:32` / `1:02:03` in seconds.
fn parse_time(s: &str) -> Option<f64> {
    s.split(':').try_fold(0.0, |a, p| {
        p.trim().parse::<f64>().ok().map(|v| a * 60.0 + v)
    })
}

#[cfg(test)]
mod tests {
    use super::parse_time;

    #[test]
    fn clocks_read_back() {
        assert_eq!(parse_time("1:32"), Some(92.0));
        assert_eq!(parse_time("1:02:03"), Some(3723.0));
        assert_eq!(parse_time("0:05"), Some(5.0));
        assert_eq!(parse_time("x"), None);
    }
}
