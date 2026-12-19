//! A terminal column that a shim takes over: the files pane (`yazi`) or the editor (`nvim FILE`) drawn in the terminal's place until it closes; then the shim gets its answer and the shell is back.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use gpui::{
    AnyView, AnyWindowHandle, App, Context, Entity, FocusHandle, Focusable, Subscription,
    WeakEntity, Window, div, prelude::*,
};

pub use super::events::{Asked, CdAsked, Written};
use super::plan::{done_json, refused_json};
use super::setup::{self, Incoming};
use crate::editor::asks::Ask;
use crate::editor::view::{EditorView, Exited as EditorExited, Wrote};
use crate::files::view::{Closed, FilesView, OpenFile};
use crate::shell::column::{Column, Header};
use crate::term::view::TermView;

/// What covers the terminal, and the shim waiting for it.
struct Over {
    view: AnyView,
    focus: FocusHandle,
    header: Box<dyn Fn(&App) -> Header>,
    editor: Option<Entity<EditorView>>,
    conn: Option<UnixStream>,
    _subs: Vec<Subscription>,
}

fn viewed(path: &std::path::Path) -> bool {
    use crate::viewers::{Kind, kind_of};
    kind_of(path).is_some_and(|k| k != Kind::Typst)
}

pub struct TermHost {
    term: Entity<TermView>,
    over: Option<Over>,
    /// The files pane under an editor opened from it.
    below: Option<Over>,
}

impl TermHost {
    /// The terminal it shows.
    pub fn term(&self) -> &Entity<TermView> {
        &self.term
    }

    /// The editor over it, when that is what shows.
    pub fn shown_editor(&self) -> Option<&Entity<EditorView>> {
        self.over.as_ref()?.editor.as_ref()
    }
}

thread_local! {
    static HOSTS: RefCell<HashMap<String, (WeakEntity<TermHost>, AnyWindowHandle)>> =
        RefCell::default();
    static LISTENING: RefCell<bool> = const { RefCell::new(false) };
}

/// The terminal column of `session`, open to its shims' takeovers.
pub fn wrap(
    term: Entity<TermView>,
    session: &str,
    window: &Window,
    cx: &mut App,
) -> Entity<TermHost> {
    let host = cx.new(|cx| {
        cx.observe(&term, |_, _, cx| cx.notify()).detach();
        TermHost {
            term,
            over: None,
            below: None,
        }
    });
    let entry = (host.downgrade(), window.window_handle());
    HOSTS.with(|h| h.borrow_mut().insert(session.to_owned(), entry));
    listen(cx);
    host
}

/// The terminal of `session`'s column, while it is open.
pub fn term(session: &str, cx: &App) -> Option<Entity<TermView>> {
    let host = HOSTS.with(|h| h.borrow().get(session).map(|(host, _)| host.clone()))?;
    Some(host.upgrade()?.read(cx).term.clone())
}

/// Hands each shim's request to its session's column (once per app).
fn listen(cx: &mut App) {
    if LISTENING.with(|l| l.replace(true)) {
        return;
    }
    let Some(rx) = setup::requests() else { return };
    cx.spawn(async move |cx| {
        while let Ok(inc) = rx.recv().await {
            let found = HOSTS.with(|h| h.borrow().get(&inc.req.session).cloned());
            let Some((host, handle)) = found else {
                refuse(inc.conn);
                continue;
            };
            let mut inc = Some(inc);
            let _ = cx.update_window(handle, |_, window, cx| {
                let inc = inc.take().expect("once");
                match host.upgrade() {
                    Some(h) => h.update(cx, |h, cx| h.take_over(inc, window, cx)),
                    None => refuse(inc.conn),
                }
            });
            if let Some(inc) = inc {
                refuse(inc.conn);
            }
        }
    })
    .detach();
}

fn refuse(mut conn: UnixStream) {
    let _ = writeln!(conn, "{}", refused_json());
}

impl TermHost {
    fn take_over(&mut self, inc: Incoming, window: &mut Window, cx: &mut Context<Self>) {
        if self.over.is_some() {
            return refuse(inc.conn);
        }
        let req = inc.req;
        if req.prog == "cd" {
            let conn = inc.conn;
            return cx.emit(CdAsked { dir: req.dir, conn });
        }
        let over = if req.prog == "yazi" {
            let dir = PathBuf::from(req.dir.unwrap_or(req.cwd));
            self.files(dir, window, cx)
        } else {
            let files: Vec<PathBuf> = req.files.iter().map(PathBuf::from).collect();
            if !files.is_empty() && files.iter().all(|f| viewed(f)) {
                let mut conn = inc.conn;
                let _ = writeln!(conn, "{}", done_json(0, None));
                return files.into_iter().for_each(|f| cx.emit(OpenFile(f, None)));
            }
            self.editor(&files, (Path::new(&req.cwd), req.line), window, cx)
        };
        window.focus(&over.focus, cx);
        self.over = Some(Over {
            conn: Some(inc.conn),
            ..over
        });
        cx.notify();
    }

    fn files(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Over {
        let files = cx.new(|cx| FilesView::new(dir, cx));
        let closed = cx.subscribe_in(&files, window, |h, f, _: &Closed, w, cx| {
            let cwd = f.read(cx).cwd().display().to_string();
            h.give_back(Some(cwd), w, cx);
        });
        let open = cx.subscribe_in(&files, window, |h, _, OpenFile(p, line), w, cx| {
            if viewed(p) {
                return cx.emit(OpenFile(p.clone(), *line));
            }
            let editor = h.editor(std::slice::from_ref(p), (p, *line), w, cx);
            // The editor covers the files pane; its `:q` brings the files pane back.
            let below = h.over.take();
            w.focus(&editor.focus, cx);
            h.over = Some(Over {
                conn: None,
                ..editor
            });
            h.below = below;
            cx.notify();
        });
        let header = {
            let f = files.clone();
            Box::new(move |cx: &App| f.read(cx).header(cx))
        };
        over(files, header, vec![closed, open], cx)
    }

    /// The editor on `files`, the first at `line`; without files an empty one in `cwd`.
    fn editor(
        &mut self,
        files: &[PathBuf],
        (cwd, line): (&Path, Option<u32>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Over {
        let editor = cx.new(|cx| match files.first() {
            Some(f) => EditorView::open(f, line, (None, Some(cwd)), window, cx),
            None => EditorView::blank(cwd, window, cx),
        });
        for f in files {
            crate::picker::recent_files::remember(f);
        }
        for f in files.iter().skip(1) {
            editor.read(cx).open_file(f, None);
        }
        let exited = cx.subscribe_in(&editor, window, |h, _, _: &EditorExited, w, cx| {
            h.give_back(None, w, cx);
        });
        let asks = cx.subscribe(&editor, |_, e, ask: &Ask, cx| {
            cx.emit(Asked(e, ask.clone()))
        });
        let wrote = cx.subscribe(&editor, |_, _, w: &Wrote, cx| cx.emit(Written(w.0.clone())));
        let header = {
            let e = editor.clone();
            Box::new(move |cx: &App| e.read(cx).header(cx))
        };
        Over {
            editor: Some(editor.clone()),
            ..over(editor, header, vec![exited, asks, wrote], cx)
        }
    }

    /// The covering view closed: the one below it comes back, else the terminal, and the
    /// waiting shim gets its answer.
    fn give_back(&mut self, cwd: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(over) = self.over.take() else { return };
        if let Some(mut conn) = over.conn {
            let _ = writeln!(conn, "{}", done_json(0, cwd.as_deref()));
        }
        self.over = self.below.take();
        let focus = match &self.over {
            Some(o) => o.focus.clone(),
            None => self.term.read(cx).focus_handle(cx),
        };
        window.focus(&focus, cx);
        cx.notify();
    }
}

fn over<V: Column + 'static>(
    view: Entity<V>,
    header: Box<dyn Fn(&App) -> Header>,
    mut subs: Vec<Subscription>,
    cx: &mut Context<TermHost>,
) -> Over {
    subs.push(cx.observe(&view, |_, _, cx| cx.notify()));
    Over {
        focus: view.read(cx).focus_handle(cx),
        view: view.into(),
        header,
        editor: None,
        conn: None,
        _subs: subs,
    }
}

impl Focusable for TermHost {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.over {
            Some(o) => o.focus.clone(),
            None => self.term.read(cx).focus_handle(cx),
        }
    }
}

impl Column for TermHost {
    fn header(&self, cx: &App) -> Header {
        match &self.over {
            Some(o) => (o.header)(cx),
            None => self.term.read(cx).header(cx),
        }
    }

    fn armed(&self, cx: &App) -> Option<std::time::Instant> {
        match &self.over {
            Some(_) => None,
            None => Column::armed(self.term.read(cx), cx),
        }
    }

    fn icon(&self, cx: &App) -> &'static str {
        match &self.over {
            Some(_) => "",
            None => self.term.read(cx).icon(cx),
        }
    }

    fn preview(&self, n: usize, cx: &App) -> Vec<String> {
        match &self.over {
            Some(_) => Vec::new(),
            None => self.term.read(cx).tail(n),
        }
    }
}

impl Render for TermHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shown = match &self.over {
            Some(o) => o.view.clone(),
            None => self.term.clone().into(),
        };
        div().size_full().child(shown)
    }
}
