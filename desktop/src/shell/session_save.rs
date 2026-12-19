//! The session as the app holds it now: every window in rail order (the shown one's columns live
//! in the shell, the others' parked), each window's columns by kind, the drafts.

use gpui::{App, Entity};

use super::deskops::Parked;
use super::desks::Desk;
use super::strip::{AGENT, ColId, Strip};
use super::view::{Shell, Slot};
use crate::browser::view::BrowserView;
use crate::editor::view::EditorView;
use crate::session::model::{Col, Kind, Session, Win, window_host};
use crate::viewers::view::ViewerView;

/// A window's columns by kind, borrowed from the shell or a parked desk.
struct Cols<'a> {
    strip: &'a Strip,
    todo: Option<ColId>,
    terms: &'a [(ColId, usize)],
    editor: Option<&'a (ColId, Entity<EditorView>)>,
    viewer: Option<&'a (ColId, Entity<ViewerView>, String)>,
    viewers: &'a [(ColId, std::path::PathBuf)],
    sheets: &'a [Slot],
    shell_due: bool,
}

impl<'a> Cols<'a> {
    fn parked(p: &'a Parked) -> Self {
        Cols {
            strip: &p.strip,
            todo: p.todo,
            terms: &p.terms,
            editor: p.editor.as_ref(),
            viewer: p.viewer.as_ref(),
            viewers: &p.viewers,
            sheets: p.sheets(),
            shell_due: p.shell_due,
        }
    }

    fn kind(&self, id: ColId, cx: &App) -> Option<Kind> {
        if id == AGENT {
            return Some(Kind::Agent);
        }
        if let Some((_, n)) = self.terms.iter().find(|(c, _)| *c == id) {
            return Some(Kind::Term(format!("term-{n}")));
        }
        if self.todo == Some(id) {
            return Some(Kind::Todo);
        }
        if let Some((_, editor)) = self.editor.filter(|(c, _)| *c == id) {
            let (buffers, _) = editor.read(cx).buffers();
            let files = buffers.iter().filter(|b| !b.path.is_empty());
            return Some(Kind::Editor(files.map(|b| b.path.clone()).collect()));
        }
        if let Some((.., file)) = self.viewer.filter(|(c, ..)| *c == id) {
            return Some(Kind::Viewer(file.clone()));
        }
        if let Some((_, path)) = self.viewers.iter().find(|(c, _)| *c == id) {
            return Some(Kind::Viewer(path.to_string_lossy().into_owned()));
        }
        let slot = self.sheets.iter().find(|s| s.id == id)?;
        let browser = slot.sheet.view().downcast::<BrowserView>().ok()?;
        Some(Kind::Browser(browser.read(cx).url().to_string()))
    }

    fn win(&self, desk: &Desk<Parked>, seen: Option<(String, String)>, cx: &App) -> Win {
        let (agent_name, agent_cwd) = seen.unzip();
        let focused = self.strip.focused();
        let mut win = Win {
            agent: desk.agent.clone(),
            agent_name,
            agent_cwd,
            host: window_host(desk.host.as_deref(), desk.agent.as_ref()),
            name: desk.name.clone(),
            root: desk.root.clone(),
            dir: desk.dir.clone(),
            views: self.strip.views.n,
            arrangement: self.strip.views.arr,
            shell_due: self.shell_due,
            ..Win::default()
        };
        for (id, share, max) in self.strip.widths() {
            let Some(kind) = self.kind(id, cx) else {
                continue;
            };
            if id == focused {
                win.focus = win.cols.len();
            }
            win.cols.push(Col { kind, share, max });
        }
        win
    }
}

impl Shell {
    /// The session as the app holds it now.
    pub(super) fn snapshot(&self, cx: &App) -> Session {
        let live = Cols {
            strip: &self.strip,
            todo: self.todo,
            terms: &self.terms,
            editor: self.editor.as_ref(),
            viewer: self.viewer.as_ref(),
            viewers: &self.viewers,
            sheets: &self.sheets,
            shell_due: self.shell_due,
        };
        let at = self.desks.at();
        let list = &self.agents.read(cx).state().list;
        let seen = |d: &Desk<Parked>| {
            let id = d.agent.as_ref()?;
            let listed = list.iter().find(|a| a.id() == *id);
            listed
                .map(|a| (a.name.clone(), a.cwd.clone()))
                .or_else(|| self.saver.known.get(id).cloned())
        };
        let windows = (self.desks.list().iter().enumerate())
            .map(|(i, d)| {
                if i == at {
                    live.win(d, seen(d), cx)
                } else {
                    Cols::parked(&d.park).win(d, seen(d), cx)
                }
            })
            .collect();
        let mut session = Session {
            windows,
            shown: at,
            drafts: self.saver.drafts.drafts.clone(),
            places: self.agents.read(cx).places(),
        };
        session.drop_gone(&list.iter().map(|a| a.id()).collect::<Vec<_>>());
        if let Some(id) = &self.saver.drafted {
            let composer = self.agents.read(cx).composer.read(cx);
            session.set_draft(id, composer.composer.text.clone());
        }
        session
    }
}
