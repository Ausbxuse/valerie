//! Pictures on the server: uploading a message's pictures before it is typed in, and the
//! ones a message names fetched back (a gpui asset, so each is fetched once and the view
//! redraws when it arrives).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gpui::{App, Asset, Image, ImageFormat, RenderImage};
use valerie_proto::images::{image_ext, with_images};
use valerie_proto::{AgentId, routes};

use crate::client;

/// Uploads `images` for agent `id`, then types `text` with their kept paths under it.
pub fn send(id: &AgentId, text: &str, images: &[Arc<Vec<u8>>]) -> Result<(), String> {
    let mut paths = Vec::with_capacity(images.len());
    for bytes in images {
        let kept = client::post_bytes(&id.route(&routes::images(id.pid)), bytes)?;
        paths.push(kept.trim().to_owned());
    }
    client::send(id.route(&routes::send(id.pid)), &with_images(text, &paths))
}

/// The route an image the agent was sent is served at.
pub fn route(id: &AgentId, path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or_default();
    id.route(&routes::image(id.pid, name))
}

/// Each fetched picture's size in image px, by route: what it's drawn at, never more.
static NATURAL: Mutex<Option<HashMap<String, (u32, u32)>>> = Mutex::new(None);

/// The size in image px of the picture at `route`, once fetched.
pub fn natural(route: &str) -> Option<(u32, u32)> {
    let sizes = NATURAL.lock().ok()?;
    sizes.as_ref()?.get(route).copied()
}

/// Keeps the size in image px of the picture loaded from `key` (a route, a URL or a path).
pub fn remember(key: String, size: (u32, u32)) {
    if let Ok(mut sizes) = NATURAL.lock() {
        sizes.get_or_insert_default().insert(key, size);
    }
}

/// An image fetched from its route (or a web address) and decoded; `None` when it can't be had.
pub struct Fetched;

impl Asset for Fetched {
    type Source = String;
    type Output = Option<Arc<RenderImage>>;

    fn load(route: String, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let svg = cx.svg_renderer();
        async move {
            let bytes = client::get_bytes(&route).ok()?;
            let image = Image::from_bytes(format(&bytes)?, bytes);
            let data = image.to_image_data(svg).ok()?;
            let size = data.size(0);
            remember(
                route,
                (size.width.0.max(0) as u32, size.height.0.max(0) as u32),
            );
            Some(data)
        }
    }
}

/// gpui's format for the bytes the server keeps.
pub fn format(bytes: &[u8]) -> Option<ImageFormat> {
    Some(match image_ext(bytes)? {
        "png" => ImageFormat::Png,
        "jpg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        _ => ImageFormat::Webp,
    })
}
