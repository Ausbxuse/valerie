//! A file opened in a window on another machine (an agent there, or a picked host) opens there,
//! never this machine's copy of the same path: text in the editor as nvim on that host (over
//! ssh), pictures and PDFs in a viewer of the file read through that host's server (`GET
//! /file`; Alt-v's viewer beside the editor too, read again when the editor writes), a folder in
//! nothing but a note on screen (the files pane is off in such a window, iter-864).

use std::path::{Path, PathBuf};

use std::time::Duration;

use gpui::{Context, Entity, Task, Window, div, prelude::*, px};
use valerie_proto::routes;

use super::view::Shell;
use crate::client;
use crate::icons::icon;
use crate::keys::bind;
use crate::shell::keymap::Action;
use crate::theme::{Theme, size};
use crate::viewers::view::ViewerView;
use crate::viewers::{Kind, kind_of};

/// How long the note on a remote folder stays.
const NOTE_FOR: Duration = Duration::from_secs(6);

/// A folder opened in a window on another host, said on screen: its host and path, and the key
/// of the shell there.
pub struct FolderNote {
    host: String,
    dir: String,
    _clear: Task<()>,
}

impl FolderNote {
    pub fn view(&self, theme: &Theme) -> gpui::Div {
        let key = bind::current().labels(Action::NewTerminal);
        let key = key.first().cloned().unwrap_or_default();
        let line = div()
            .flex()
            .items_center()
            .gap(px(size::CAPSULE_PAD()))
            .h(px(size::CAPSULE_H() * 1.5))
            .px(px(size::CAPSULE_PAD() * 2.0))
            .rounded(px(size::CAPSULE_RADIUS()))
            .bg(theme.page)
            .shadow(crate::theme::shadows(&theme.lift))
            .font_family(crate::fonts::MONO)
            .text_size(px(size::CAPSULE_TEXT()))
            .whitespace_nowrap()
            .child(icon("server").text_color(theme.text_2))
            .child(div().text_color(theme.text).child(self.host.clone()))
            .child(div().text_color(theme.text_3).child(self.dir.clone()))
            .child(
                div()
                    .pl(px(size::CAPSULE_PAD()))
                    .text_color(theme.text_2)
                    .child(key),
            )
            .child(
                div()
                    .text_color(theme.text_3)
                    .child(format!("the shell on {}", self.host)),
            );
        let at = div()
            .absolute()
            .bottom(px(size::NOTE_BOTTOM()))
            .left_0()
            .w_full()
            .flex()
            .justify_center()
            .child(line);
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(gpui::deferred(at))
    }
}

/// Where a path goes.
#[derive(Debug, PartialEq, Eq)]
pub enum Place {
    /// A viewer column (a picture, PDF, video); a typst source is edited.
    Viewer,
    /// The editor (anything else; a folder in a local window too, as before).
    Editor,
}

pub fn place(path: &Path) -> Place {
    match kind_of(path) {
        Some(k) if k != Kind::Typst => Place::Viewer,
        _ => Place::Editor,
    }
}

/// Where a remote file's bytes are kept for its viewer: under `dir`, by host and full path.
pub fn kept_at(dir: &Path, host: &str, path: &Path) -> PathBuf {
    let rel = path.strip_prefix("/").unwrap_or(path);
    dir.join("valerie-remote").join(host).join(rel)
}

/// The folder `host`'s files are kept under (its `/`).
pub(super) fn kept_root(host: &str) -> PathBuf {
    kept_at(&runtime_dir(), host, Path::new("/"))
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from)
}

/// The file from the server of `server` (a host name as the agents list has it), kept in the
/// runtime folder for the viewer; fetched in ranges, so a video of any size opens.
fn fetch(server: &str, host: &str, path: &Path) -> Result<PathBuf, String> {
    let route = routes::on(server, &routes::file(&path.to_string_lossy()));
    let kept = kept_at(&runtime_dir(), host, path);
    if let Some(dir) = kept.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    client::get_to_file(&route, &kept)?;
    Ok(kept)
}

/// Whether `path` is a folder on `host` (one call on the shared ssh connection).
fn is_dir_on(host: &str, path: &Path) -> bool {
    let words = [
        "test".into(),
        "-d".into(),
        path.to_string_lossy().into_owned(),
    ];
    let status = crate::term::remote::over_ssh(host, &words).status();
    status.is_ok_and(|s| s.success())
}

impl Shell {
    /// The window's host as the server names it (routes go through it): the picked host, else
    /// the agent's.
    fn window_server(&self, cx: &gpui::App) -> String {
        match self.desks.host() {
            Some(h) => h.to_string(),
            None => self
                .shown_agent(cx)
                .map(|a| a.host.clone())
                .unwrap_or_default(),
        }
    }

    /// Opens `path` on `host` (`line` for the editor), as the module says.
    pub(super) fn open_remote(
        &mut self,
        host: String,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let server = self.window_server(cx);
        let viewed = place(&path) == Place::Viewer;
        let (h, p) = (host.clone(), path.clone());
        let found = cx.background_spawn(async move {
            match viewed {
                true => fetch(&server, &h, &p).map(Some),
                false => Ok((!is_dir_on(&h, &p)).then_some(p)),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let shown = path.display();
            match found.await {
                Ok(Some(kept)) if viewed => {
                    let on = (kept_root(&host), host);
                    let _ = this.update_in(cx, |this, window, cx| {
                        let viewer = this.open_viewer(kept, window, cx);
                        viewer.update(cx, |v, _| v.on_host(on.0, on.1));
                    });
                }
                Ok(Some(file)) => {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.edit(file, Some(host), line, window, cx)
                    });
                }
                Ok(None) => {
                    let dir = shown.to_string();
                    let _ = this.update(cx, |this, cx| this.note_folder(host, dir, cx));
                }
                Err(why) => eprintln!("valerie: can't read {shown} on {host}: {why}"),
            }
        })
        .detach();
    }
}

impl Shell {
    /// Says on screen that `dir` is a folder on `host`, for a while.
    fn note_folder(&mut self, host: String, dir: String, cx: &mut Context<Self>) {
        let clear = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTE_FOR).await;
            let _ = this.update(cx, |this, cx| {
                this.folder_note = None;
                cx.notify();
            });
        });
        self.folder_note = Some(FolderNote {
            host,
            dir,
            _clear: clear,
        });
        cx.notify();
    }

    /// Alt-v beside the editor on `host`: a viewer of the host's `file`, read through its server.
    pub(super) fn view_beside_remote(
        &mut self,
        host: String,
        file: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let server = self.window_server(cx);
        let (h, p) = (host.clone(), PathBuf::from(&file));
        let found = cx.background_spawn(async move { fetch(&server, &h, &p) });
        cx.spawn_in(window, async move |this, cx| match found.await {
            Ok(kept) => {
                let on = Some((kept_root(&host), host));
                let _ = this.update_in(cx, |this, window, cx| {
                    this.show_beside(kept, file, on, window, cx)
                });
            }
            Err(why) => {
                let _ = this.update(cx, |s, _| s.pending_search = None);
                eprintln!("valerie: can't read {file} on {host}: {why}");
            }
        })
        .detach();
    }

    /// The editor on `host` wrote `file`: the viewer beside it reads the host's copy again.
    pub(super) fn refetch_beside(
        &mut self,
        host: String,
        viewer: Entity<ViewerView>,
        file: &str,
        cx: &mut Context<Self>,
    ) {
        let server = self.window_server(cx);
        let p = PathBuf::from(file);
        let found = cx.background_spawn(async move { fetch(&server, &host, &p) });
        cx.spawn(async move |_, cx| match found.await {
            Ok(_) => viewer.update(cx, |v, cx| v.reload(cx)),
            Err(why) => eprintln!("valerie: can't read again: {why}"),
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_and_pdfs_are_viewed_the_rest_edited() {
        for (path, want) in [
            ("/w/a.png", Place::Viewer),
            ("/w/paper.PDF", Place::Viewer),
            ("/w/clip.webm", Place::Viewer),
            ("/w/notes.md", Place::Editor),
            ("/w/main.typ", Place::Editor),
            ("/w/src", Place::Editor),
        ] {
            assert_eq!(place(Path::new(path)), want, "{path}");
        }
    }

    #[test]
    fn a_remote_file_is_kept_by_host_and_path() {
        let at = kept_at(Path::new("/run/u"), "hub1", Path::new("/home/z/a.png"));
        assert_eq!(at, Path::new("/run/u/valerie-remote/hub1/home/z/a.png"));
    }
}
