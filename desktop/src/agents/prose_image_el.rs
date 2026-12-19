//! A picture block drawn centred (a reply's as a grid of thumbnails, `thumbs`, a video's or PDF's its still) at its natural size (one image px a px), never wider than the column nor taller than `PICTURE_MAX_H()`: from this machine's disk (the viewers' decoder), a remote note's or agent's host (`GET /file`) or the web, each loaded and decoded once; a click opens it (a reply's in the conversation's lightbox, a note's in the viewer).

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Asset, Div, ObjectFit, RenderImage, Stateful, Window, div, img, prelude::*,
    px, relative,
};
use valerie_proto::routes;

use crate::agents::attachments::lightbox::natural_fit;
use crate::agents::attachments::remote::{Fetched, natural, remember};
use crate::agents::prose::Picture;
use crate::agents::prose::media::{Src, source};
use crate::agents::rows::OnKey;
use crate::theme::Theme;
use crate::theme::size::{PICTURE_MAX_H, THUMB_ASPECT, THUMB_GAP, THUMB_RADIUS};

/// Where a text's relative pictures are: the note's (or the agent's) folder, on `host` when it
/// isn't this machine; `open` gets a clicked picture's key (else the viewer opens it).
#[derive(Clone, Default)]
pub struct Media {
    pub dir: Option<PathBuf>,
    pub host: Option<String>,
    pub open: Option<OnKey>,
}

/// Picture `p`'s key (its route on `media.host`, its URL or its path here), the target the
/// viewer opens, and whether it is read from this machine's disk.
pub fn key(p: &Picture, media: &Media) -> Option<(String, String, bool)> {
    Some(match (source(&p.src, media.dir.as_deref())?, &media.host) {
        (Src::Web(url), _) => (url.clone(), url, false),
        (Src::File(path), Some(host)) => {
            let path = path.to_string_lossy().into_owned();
            (routes::on(host, &routes::file(&path)), path, false)
        }
        (Src::File(path), None) => {
            let path = path.to_string_lossy().into_owned();
            (path.clone(), path, true)
        }
    })
}

/// Picture `p` (a video, recording or PDF as `embed` draws it); one that names no picture file
/// shows its alt text.
pub fn picture(p: &Picture, media: &Media, theme: &Theme, id: &str) -> AnyElement {
    if let Some(embed) = super::embed::embed(p, media, theme, id) {
        return embed;
    }
    let Some((key, open, disk)) = key(p, media) else {
        return alt(p, theme);
    };
    let size = natural(&key);
    let image = loaded(&key, disk);
    let frame = clickable(div().id(format!("pic-{id}")).max_w_full(), key, open, media);
    let frame = match size {
        Some((w, h)) => {
            let (w, h) = natural_fit(w as f32, h as f32, 1.0, f32::MAX, PICTURE_MAX_H());
            let image = image.size_full().object_fit(ObjectFit::Contain);
            frame.w(px(w)).aspect_ratio(w / h).child(image)
        }
        None => frame.max_h(px(PICTURE_MAX_H())).child(image.max_w_full()),
    };
    div()
        .flex()
        .justify_center()
        .child(frame)
        .into_any_element()
}

/// A reply's pictures as iter-864's grid under its prose: four to the column, each cell
/// 1.6 times as wide as tall with the picture covering it; a click opens it as `picture`'s.
pub fn thumbs(pics: &[&Picture], media: &Media, theme: &Theme, id: &str) -> AnyElement {
    let cell = |n: usize, p: &Picture| {
        // a percentage padding is of the share's width: the cell's height (taffy's aspect
        // ratio in a flex share comes out 0)
        let cell = div()
            .id(format!("thumb-{id}-{n}"))
            .w_full()
            .pb(relative(1.0 / THUMB_ASPECT))
            .relative()
            .rounded(px(THUMB_RADIUS()))
            .overflow_hidden()
            .bg(theme.bg_2);
        if let Some((still, path)) = super::embed::thumb(p, media) {
            let still = still.absolute().inset_0().size_full();
            let cell = super::embed::opens(cell, &path).child(still.object_fit(ObjectFit::Cover));
            return div().flex_1().min_w_0().child(cell);
        }
        let cell = match key(p, media) {
            Some((key, open, disk)) => {
                // out of the flow: its natural size must not size the row
                let image = loaded(&key, disk).absolute().inset_0().size_full();
                let image = image.object_fit(ObjectFit::Cover);
                clickable(cell, key, open, media).child(image)
            }
            None => cell.child(div().absolute().inset_0().child(alt(p, theme))),
        };
        div().flex_1().min_w_0().child(cell)
    };
    // rows of four equal shares; a short row keeps its cells at a quarter
    let rows = pics.chunks(4).enumerate().map(|(r, row)| {
        let cells = row.iter().enumerate().map(|(n, p)| cell(r * 4 + n, p));
        let fill = (row.len()..4).map(|_| div().flex_1());
        div()
            .flex()
            .gap(px(THUMB_GAP()))
            .children(cells)
            .children(fill)
    });
    div()
        .flex()
        .flex_col()
        .gap(px(THUMB_GAP()))
        .children(rows)
        .into_any_element()
}

/// The picture at `key`, read from this machine's disk or fetched.
fn loaded(key: &str, disk: bool) -> gpui::Img {
    let route = key.to_string();
    match disk {
        true => img(move |w: &mut Window, cx: &mut App| {
            w.use_asset::<OnDisk>(&route, cx).flatten().map(Ok)
        }),
        false => img(move |w: &mut Window, cx: &mut App| {
            w.use_asset::<Fetched>(&route, cx).flatten().map(Ok)
        }),
    }
}

/// `frame` opens its picture on a click: in `media`'s lightbox, else the viewer opens `open`.
fn clickable(frame: Stateful<Div>, key: String, open: String, media: &Media) -> Stateful<Div> {
    let on_open = media.open.clone();
    frame
        .cursor_pointer()
        .on_click(move |_, window, cx| match &on_open {
            Some(f) => f(&key, window, cx),
            None => crate::browser::links::open(&open, window, cx),
        })
}

/// A picture that can't be drawn: its alt text (else its target), dimmed.
fn alt(p: &Picture, theme: &Theme) -> AnyElement {
    let text = if p.alt.is_empty() { &p.src } else { &p.alt };
    div()
        .text_color(theme.text_2)
        .child(text.clone())
        .into_any_element()
}

/// A picture on this machine's disk, decoded off the UI thread; one missing where the note
/// says is looked for in its vault (Obsidian's attachments).
struct OnDisk;

impl Asset for OnDisk {
    type Source = String;
    type Output = Option<Arc<RenderImage>>;

    fn load(key: String, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        from_disk(key)
    }
}

async fn from_disk(key: String) -> Option<Arc<RenderImage>> {
    let path = crate::editor::wiki::resolve(std::path::Path::new(&key));
    let svg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let pic = crate::viewers::picture::decode(&path, svg).ok()?;
    remember(key, pic.natural);
    Some(pic.image)
}
