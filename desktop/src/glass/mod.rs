//! The window's glass backdrop, as iter-864 drew it (mode: see mode.rs): baked is the desktop
//! wallpaper blurred and tinted toward the theme, computed once off the UI thread, cached, and
//! redone only when the wallpaper changes; compositor leaves the window translucent for the
//! compositor to blur.

mod bake;
pub use bake::cache_dir;
mod mode;
mod tone;
mod watch;

use std::{collections::HashMap, sync::Arc};

use gpui::{AnyElement, App, Global, Hsla, ObjectFit, RenderImage, img, prelude::*};
use image::Frame;

pub use mode::{Mode, mode, root_bg, sheet_bg, shown};
#[cfg(test)]
pub(crate) use mode::{ROOT_ALPHA, root_over};

/// Baked pictures per theme (dark?), the bakes in flight, and the wallpaper's generation.
#[derive(Default)]
struct Glass {
    pictures: HashMap<bool, Option<Arc<RenderImage>>>,
    pending: Vec<bool>,
    generation: u64,
}

impl Global for Glass {}

fn glass(cx: &mut App) -> &mut Glass {
    if !cx.has_global::<Glass>() {
        cx.set_global(Glass::default());
        watch::start(cx);
    }
    cx.global_mut::<Glass>()
}

/// Baked mode: the frosted wallpaper filling the window (cover-fit), drawn first. Starts the
/// bake for this theme when there is no picture yet; the windows redraw when it lands.
pub fn backdrop(dark: bool, backdrop: Hsla, cx: &mut App) -> Option<AnyElement> {
    if shown(dark) != Mode::Baked {
        return None;
    }
    let g = glass(cx);
    if let Some(picture) = g.pictures.get(&dark) {
        let picture = picture.clone()?;
        let fill = img(picture).absolute().top_0().left_0().size_full();
        return Some(fill.object_fit(ObjectFit::Cover).into_any_element());
    }
    if !g.pending.contains(&dark) {
        g.pending.push(dark);
        start_bake(dark, backdrop, g.generation, cx);
    }
    None
}

fn start_bake(dark: bool, backdrop: Hsla, generation: u64, cx: &mut App) {
    let rgb = backdrop.to_rgb();
    let bg = [rgb.r, rgb.g, rgb.b].map(|v| v * 255.0);
    let task = cx
        .background_executor()
        .spawn(async move { bake::bake(dark, bg) });
    cx.spawn(async move |cx| {
        let picture = task.await;
        cx.update(|cx| {
            let g = cx.global_mut::<Glass>();
            g.pending.retain(|d| *d != dark);
            if g.generation == generation {
                let p = picture.map(|p| Arc::new(RenderImage::new(vec![Frame::new(p)])));
                g.pictures.insert(dark, p);
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

/// The wallpaper changed: drop the pictures; the next frame bakes the new one.
fn forget(cx: &mut App) {
    let g = cx.global_mut::<Glass>();
    g.generation += 1;
    let old: Vec<_> = g.pictures.drain().filter_map(|(_, p)| p).collect();
    for p in old {
        cx.drop_image(p, None);
    }
    cx.refresh_windows();
}
