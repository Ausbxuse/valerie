//! The review column's gpui view: keys to `keys::Review`; Enter (the file at the line the agent's
//! machine finds the hunk on) and q/Esc told to the shell, confirmed reverts done by the agent's
//! server, `ga`'s hunk put on the composer; the column's header says the question or note. Its
//! rows are drawn by `rows_el`.

use std::path::PathBuf;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, UniformListScrollHandle,
    WeakEntity, Window, div, prelude::*,
};
use valerie_proto::{AgentId, Diff, Hunk, routes};

use super::keys::{Out, Review};
use super::model::{File, first_change, new_before, text};
use crate::agents::tray::short_path;
use crate::agents::view::AgentsView;
use crate::client;
use crate::files::view::Closed;
use crate::picker::item::tilde;
use crate::shell::column::{Column, Header, State, Tint};
use crate::theme::Theme;

/// A turn to review: its files, and the conversation it is from (for the agent's name and state,
/// and the composer `ga` adds to).
#[derive(Clone)]
pub struct Turn {
    pub files: Vec<File>,
    pub thread: WeakEntity<AgentsView>,
}

impl Turn {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// `R` in the thread: the review column for this turn, asked of the shell.
pub struct Requested(pub Turn, pub AgentId);

/// Enter: this file in the editor, the cursor on this line (1-based).
pub struct OpenAt(pub PathBuf, pub u32);

impl EventEmitter<Requested> for AgentsView {}

pub struct ReviewView {
    pub(super) review: Review,
    /// The agent's name.
    pub(super) who: String,
    /// Each file's path as shown (inside the agent's folder, else from `~`).
    pub(super) names: Vec<String>,
    /// Each hunk's lines as drawn (tabs as spaces), by file.
    pub(super) code: Vec<Vec<Vec<String>>>,
    /// The agent's folder and machine, for the column's header.
    place: String,
    agent: AgentId,
    thread: WeakEntity<AgentsView>,
    focus: FocusHandle,
    pub(super) scroll: UniformListScrollHandle,
}

impl EventEmitter<OpenAt> for ReviewView {}
impl EventEmitter<Closed> for ReviewView {}

impl ReviewView {
    pub fn new(turn: Turn, agent: AgentId, cx: &mut Context<Self>) -> Self {
        let Turn { files, thread } = turn;
        let list = thread.read_with(cx, |v, _| v.state().list.clone());
        let list = list.unwrap_or_default();
        let of = list.iter().find(|a| a.id() == agent);
        let cwd = of.map(|a| a.cwd.clone()).unwrap_or_default();
        let name = |f: &File| tilde(&short_path(&f.path, &cwd));
        let drawn = |h: &Diff| {
            h.lines
                .iter()
                .map(|l| l.text.replace('\t', "    "))
                .collect()
        };
        let code = files.iter().map(|f| f.hunks.iter().map(drawn).collect());
        let view = ReviewView {
            who: of.map(|a| a.name.clone()).unwrap_or_default(),
            names: files.iter().map(name).collect(),
            code: code.collect(),
            place: match agent.host.as_str() {
                "" => cwd,
                host => format!("{cwd} · {host}"),
            },
            review: Review::new(files),
            agent,
            thread,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
        };
        view.locate(cx);
        view
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.alt || k.modifiers.platform {
            return;
        }
        let named = matches!(
            k.key.as_str(),
            "enter" | "escape" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
        );
        let key = match k.key_char.as_deref() {
            _ if k.modifiers.control => format!("ctrl+{}", k.key),
            Some(ch) if !named && !ch.is_empty() => ch.to_string(),
            _ => k.key.clone(),
        };
        match self.review.key(&key) {
            Out::Ignored => return,
            Out::Draw => self.reveal(),
            Out::Open(fh, by) => self.open(fh, by, cx),
            Out::Send(f, h) => self.send((f, h), cx),
            Out::Revert(which) => self.revert(which, cx),
            Out::Close => cx.emit(Closed),
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The hunk as the agent's server takes it.
    fn body(&self, (f, h): (usize, usize)) -> serde_json::Value {
        let file = &self.review.files[f];
        let hunk = Hunk {
            path: file.path.clone(),
            diff: file.hunks[h].clone(),
        };
        serde_json::to_value(hunk).unwrap_or_default()
    }

    /// The hunk's file, `by` lines from where its first change now stands on the agent's machine
    /// (the file's top when it is gone).
    fn open(&self, fh: (usize, usize), by: i64, cx: &mut Context<Self>) {
        let body = self.body(fh);
        let path = PathBuf::from(&self.review.files[fh.0].path);
        let route = self.agent.route(&routes::line(self.agent.pid));
        let find = cx.background_spawn(async move {
            let line = client::post(&route, body).ok()?;
            line.trim().parse::<i64>().ok()
        });
        cx.spawn(async move |this, cx| {
            let line = find.await.map_or(1, |l| (l + by).max(1) as u32);
            this.update(cx, |_, cx| cx.emit(OpenAt(path, line)))
        })
        .detach();
    }

    /// The confirmed hunks reverted in order by the agent's server; the note says how it went.
    fn revert(&self, which: Vec<(usize, usize)>, cx: &mut Context<Self>) {
        let jobs: Vec<_> = which.iter().map(|&fh| (fh, self.body(fh))).collect();
        let route = self.agent.route(&routes::revert(self.agent.pid));
        let run = cx.background_spawn(async move {
            let each = jobs.into_iter();
            each.map(|(fh, body)| (fh, client::post(&route, body).map(drop)))
                .collect()
        });
        cx.spawn(async move |this, cx| {
            let results = run.await;
            this.update(cx, |v, cx| {
                v.review.reverted(results);
                cx.notify();
            })
        })
        .detach();
    }

    /// Each hunk looked for in its file on the agent's machine, for its line numbers.
    fn locate(&self, cx: &mut Context<Self>) {
        let each = self.review.files.iter().enumerate();
        let all = each.flat_map(|(f, file)| (0..file.hunks.len()).map(move |h| (f, h)));
        let jobs: Vec<_> = all.map(|fh| (fh, self.body(fh))).collect();
        let route = self.agent.route(&routes::line(self.agent.pid));
        let find = cx.background_spawn(async move {
            let line = |(fh, body)| {
                let at = client::post(&route, body).ok()?.trim().parse::<u32>();
                at.ok().map(|l| (fh, l))
            };
            jobs.into_iter().filter_map(line).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let found = find.await;
            this.update(cx, |v, cx| {
                for ((f, h), line) in found {
                    let before = first_change(&v.review.files[f].hunks[h]) as u32;
                    let start = line.saturating_sub(before).max(1);
                    v.review.starts.insert((f, h), start);
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// `ga`: the hunk on the agent's composer, as a card.
    fn send(&mut self, (f, h): (usize, usize), cx: &mut Context<Self>) {
        let hunk = &self.review.files[f].hunks[h];
        let first = self.review.start((f, h));
        let last = first + new_before(hunk, hunk.lines.len()).max(1) - 1;
        let at = match first == last {
            true => format!("{}:{first}", self.names[f]),
            false => format!("{}:{first}-{last}", self.names[f]),
        };
        let words = text(hunk, first);
        self.review.note = Some(format!("{at} on the agent's composer"));
        let composer = self.thread.read_with(cx, |v, _| v.composer.clone());
        if let Ok(composer) = composer {
            composer.update(cx, |c, cx| c.quote(at, words, cx));
        }
    }
}

impl Focusable for ReviewView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Column for ReviewView {
    /// The agent's folder and state (iter-864's), or what `x`/`X` asks and how it went.
    fn header(&self, cx: &App) -> Header {
        let thread = self.thread.upgrade().map(|v| v.read(cx));
        let shown = thread.filter(|v| v.state().open.as_ref() == Some(&self.agent));
        let state = match (self.review.question(), &self.review.note) {
            (Some(text), _) => Some(State {
                text,
                tint: Tint::Asks,
            }),
            (None, Some(note)) => Some(State {
                text: note.clone(),
                tint: Tint::Plain,
            }),
            (None, None) => shown.and_then(|v| v.header(cx).state),
        };
        Header {
            mode: "NORM",
            place: self.place.clone(),
            state,
            ..Header::default()
        }
    }

    fn icon(&self, _: &App) -> &'static str {
        "branch"
    }
}

impl Render for ReviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::current(window).conversation();
        div()
            .id("review")
            .key_context("Review")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.summary(&t))
            .child(self.rows(cx))
    }
}
