//! config.toml changed outside the app (by hand, by nix): its folder is watched (inotify, no
//! polling) and each change that alters the text becomes this run's config, applied live as the
//! app's own writes are; so is each save of a theme file beside it (`themes/dark.toml`).

use futures::StreamExt;
use gpui::App;

/// Follows the file for the app's life; nothing when there is no path or no folder.
pub fn follow(cx: &mut App) {
    crate::theme::overrides::reload();
    themes(cx);
    let Some(path) = super::path() else { return };
    if !path.parent().is_some_and(|d| d.is_dir()) {
        return;
    }
    let (tx, mut rx) = futures::channel::mpsc::unbounded();
    crate::watch::file(&path, crate::watch::CHANGED, tx);
    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            cx.update(|cx| super::adopt(text, cx));
        }
    })
    .detach();
}

/// The theme files' saves: the colours read again and every window redrawn.
fn themes(cx: &mut App) {
    let files = ["dark", "light"].map(crate::theme::overrides::file);
    let there = |p: &std::path::PathBuf| p.parent().is_some_and(|d| d.is_dir());
    for path in files.into_iter().flatten().filter(there) {
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        crate::watch::file(&path, crate::watch::CHANGED, tx);
        cx.spawn(async move |cx| {
            while rx.next().await.is_some() {
                cx.update(|cx| {
                    crate::theme::overrides::reload();
                    cx.set_global(super::Config);
                    cx.refresh_windows();
                });
            }
        })
        .detach();
    }
}
