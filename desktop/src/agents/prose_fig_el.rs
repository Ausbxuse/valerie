//! Figures drawn in the one prose renderer (replies and notes): a block figure centred at its
//! size (never wider than the column), inline math a picture for `para_el` to set on the baseline. Each is rendered
//! once per source, colour and scale, off the UI thread (a gpui `Asset`); until it is ready, or
//! when its source doesn't render, its source shows instead (a code card; inline, code text).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gpui::{
    AnyElement, App, Asset, Hsla, ObjectFit, RenderImage, Rgba, Window, div, img, prelude::*, px,
};

use crate::agents::prose::FigKind;
use crate::theme::Theme;
use crate::theme::size::REPLY_FONT;
use svg::{FigSize, render};

#[path = "prose_fig_svg.rs"]
mod svg;

/// A figure's identity in the cache: kind, source, text colour (0xRRGGBB).
type Id = (FigKind, String, u32);

/// Each figure's outcome, whatever the scale: its size, or why it didn't render.
static DONE: Mutex<Option<HashMap<Id, Result<FigSize, String>>>> = Mutex::new(None);

fn done(id: &Id) -> Option<Result<FigSize, String>> {
    DONE.lock().ok()?.as_ref()?.get(id).cloned()
}

/// A figure rendered at a scale (device px a px, × 100).
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key(Id, u32);

struct Fig;

impl Asset for Fig {
    type Source = Key;
    type Output = Option<Arc<RenderImage>>;

    // Not `async fn`: that would borrow `App` into the future, which must be `'static`.
    #[allow(clippy::manual_async_fn)]
    fn load(key: Key, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let Key((kind, src, fg), scale) = key;
            let made = render(kind, &src, fg, scale as f32 / 100.0);
            let outcome = made.as_ref().map(|m| m.1).map_err(Clone::clone);
            if let Ok(mut map) = DONE.lock() {
                map.get_or_insert_default().insert((kind, src, fg), outcome);
            }
            made.ok().map(|m| m.0)
        }
    }
}

/// Math is drawn at this share of its rendered size (it is set for 16 px text).
fn math_k() -> f32 {
    REPLY_FONT() / 16.0
}

fn rgb(color: Hsla) -> u32 {
    let c = Rgba::from(color);
    let ch = |v: f32| (v * 255.0).round() as u32;
    (ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b)
}

/// The figure's picture (its render started when first laid out), `k` its px a rendered px.
fn picture(id: Id, k: f32) -> gpui::Img {
    img(move |w: &mut Window, cx: &mut App| {
        let scale = (w.scale_factor() * k * 100.0).round() as u32;
        w.use_asset::<Fig>(&Key(id.clone(), scale), cx)
            .flatten()
            .map(Ok)
    })
}

/// The language a figure's source shows in (its code card's colours).
pub fn lang(kind: FigKind) -> &'static str {
    match kind {
        FigKind::Math { .. } => "latex",
        FigKind::Mermaid => "mermaid",
        FigKind::Dot => "dot",
    }
}

/// A block figure; `source` draws its source (the code card) while it isn't ready.
pub fn block(kind: FigKind, src: &str, theme: &Theme, source: AnyElement) -> AnyElement {
    let id: Id = (kind, src.to_string(), rgb(theme.text));
    let k = match kind {
        FigKind::Math { .. } => math_k(),
        _ => 1.0,
    };
    match done(&id) {
        Some(Ok(size)) => {
            let (w, h) = (size.w * k, size.h * k);
            let pic = picture(id, k).size_full().object_fit(ObjectFit::Contain);
            let frame = div().w(px(w)).max_w_full().aspect_ratio(w / h).child(pic);
            div()
                .flex()
                .justify_center()
                .child(frame)
                .into_any_element()
        }
        Some(Err(_)) => source,
        None => pending(source, [picture(id, k)]),
    }
}

/// `shown`, with the pictures still being made laid out unseen (so their renders start).
fn pending(shown: AnyElement, pics: impl IntoIterator<Item = gpui::Img>) -> AnyElement {
    div()
        .relative()
        .child(shown)
        .children(pics.into_iter().map(|p| p.absolute().size_0()))
        .into_any_element()
}

/// A formula set in text: its picture and size (px), `depth` of it under the baseline.
pub struct Math {
    pub image: Arc<RenderImage>,
    pub w: f32,
    pub h: f32,
    pub depth: f32,
}

/// Inline math in text of this colour and size, never shrunk (its row grows); none while it is
/// rendered (the view draws again once it is) or when its source doesn't.
pub fn math(
    src: &str,
    (color, em): (Hsla, f32),
    window: &mut Window,
    cx: &mut App,
) -> Option<Math> {
    let id: Id = (
        FigKind::Math { display: false },
        src.to_string(),
        rgb(color),
    );
    let k = em / 16.0;
    let scale = (window.scale_factor() * k * 100.0).round() as u32;
    let image = window.use_asset::<Fig>(&Key(id.clone(), scale), cx)??;
    let size = done(&id)?.ok()?;
    Some(Math {
        image,
        w: size.w * k,
        h: size.h * k,
        depth: size.depth * k,
    })
}
