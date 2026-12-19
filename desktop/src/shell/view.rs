//! The window: the rail, the strip of column sheets with their headers, the system bar, and the
//! overlay over them. Carries out what `strip` decides; moves the sheets with `glide` only while
//! they move. Keys are `dispatch`'s.

use std::time::Instant;

use gpui::{App, Context, Entity, Subscription, Task, Window, div, prelude::*, px};

use super::bars::Link;
use super::column::Sheet;
use super::deskops::Parked;
use super::desks::Desks;
use super::glide::Glide;
use super::overlay::Overlay;
use super::parts::{self, Part};
use super::strip::{AGENT, ColId, Placed, Strip};
use crate::agents::view::AgentsView;
use crate::client;
use crate::editor::view::EditorView;
use crate::fonts;
use crate::status::Status;
use crate::still;
use crate::theme::{Theme, size};
use crate::update::Updater;
use crate::viewers::view::ViewerView;

pub struct Shell {
    pub(super) agents: Entity<AgentsView>,
    pub(super) agent_column: Entity<crate::agentterm::AgentColumn>,
    /// Every column's view, the agent's first; the strip keeps their order.
    pub(super) sheets: Vec<Slot>,
    pub(super) strip: Strip,
    /// The todo column, while open.
    pub(super) todo: Option<ColId>,
    /// The terminal columns and their session numbers (`term-N`).
    pub(super) terms: Vec<(ColId, usize)>,
    /// The editor column, while open: files picked open in it.
    pub(super) editor: Option<(ColId, Entity<EditorView>)>,
    /// The viewer Alt-v opened beside the editor and its file, while open.
    pub(super) viewer: Option<(ColId, Entity<ViewerView>, String)>,
    /// Space-v while the remote source is still being copied.
    pub(super) pending_search: Option<(String, String, (usize, usize))>,
    /// The viewer columns a picked file opened, and their files (column ids are never reused).
    pub(super) viewers: Vec<(ColId, std::path::PathBuf)>,
    pub(super) saver: super::restore::Saver,
    /// The picker or the navigator over the window, while open.
    pub(super) overlay: Option<Overlay>,
    /// The keys panel beside the columns, while open.
    pub(super) keys: Option<super::keys_panel::Panel>,
    /// A column changed: draw once more after this frame (a list lays out in two).
    pub(super) again: bool,
    /// The shown window was made and not yet given its shell (`window_shell.rs`): at start, it
    /// opens on the next frame.
    pub(super) shell_due: bool,
    pub(super) glide: Glide,
    pub(super) snapshots: super::snapshot::Snapshots,
    /// The stage's width at the last frame: a new one snaps the sheets into place.
    pub(super) stage_w: Option<f32>,
    /// The column focused at the last frame: a new column comes out of it.
    pub(super) was: ColId,
    pub(super) frame_at: Option<Instant>,
    /// The window's root: a focus outside it is a stray (`stray.rs`).
    pub(super) root: gpui::FocusHandle,
    pub(super) link: Link,
    /// The system bar's parts as last laid out, for the minimap's place.
    pub(super) bar_parts: super::minimap::BarParts,
    /// The rail's scroll, and the place of the tile last brought into view.
    pub(super) rail_scroll: gpui::ScrollHandle,
    pub(super) rail_shown: Option<usize>,
    /// The rail's tile held, the tiles' glides, and a move waiting for the server's list.
    pub(super) rail_drag: Option<super::rail_drag::Drag>,
    pub(super) rail_glide: super::rail_drag::RailGlide,
    pub(super) rail_hold: Option<super::rail_dnd::Hold>,
    _link: Task<()>,
    pub(super) status: Entity<Status>,
    /// The rail and the system bar (parts.rs), and the stage the bar's minimap draws: where each
    /// sheet sits, the stage's width and a sheet's height.
    rail: Entity<Part>,
    bar: Entity<Part>,
    pub(super) placed: Vec<Placed>,
    pub(super) stage: (f32, f32),
    pub(super) updater: Entity<Updater>,
    /// A folder opened in a window on another host, said on screen for a while.
    pub(super) folder_note: Option<super::remote_open::FolderNote>,
    pub(super) wheel: super::wheel::Wheel,
    /// The empty window's chosen recent file.
    pub(super) empty_sel: usize,
    /// The empty window's keys: focused while the shown window has no column.
    pub(super) empty_focus: gpui::FocusHandle,
    /// The C-f prefix armed from a column that is not a terminal.
    pub(super) prefix: super::prefix::GlobalPrefix,
    /// The windows; the shown one's columns are the fields above.
    pub(super) desks: Desks<Parked>,
    /// The waiting agents' questions, read ahead for the inbox.
    pub(super) asks: crate::inbox::ahead::Ahead,
}

/// A column's view and what the shell watches on it.
pub(super) struct Slot {
    pub(super) id: ColId,
    pub(super) sheet: Box<dyn Sheet>,
    pub(super) head: Entity<super::head::Head>,
    pub(super) _subs: Vec<Subscription>,
}

impl Shell {
    /// The live updater: it waits while the user is drafting and saves the session before it restarts.
    fn updater(
        agents: &Entity<AgentsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Updater> {
        let seen = agents.downgrade();
        let drafting = Box::new(move |w: &Window, cx: &App| {
            seen.upgrade().is_some_and(|a| a.read(cx).drafting(w, cx))
        });
        let me = cx.entity().downgrade();
        let save = Box::new(move |cx: &mut App| {
            let _ = me.update(cx, |shell, cx| shell.save_now(cx));
        });
        cx.new(|cx| Updater::new(drafting, save, window, cx))
    }

    /// What the shell hears from the agent column: opened files, review, back, the agents picker,
    /// keys for nvim.
    fn agent_subs(
        observe: Subscription,
        agents: &Entity<AgentsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        vec![
            observe,
            cx.subscribe_in(
                agents,
                window,
                |this, _, ev: &crate::files::view::OpenFile, w, cx| {
                    this.open_path_at(ev.0.clone(), ev.1, w, cx)
                },
            ),
            cx.subscribe_in(agents, window, Self::open_review),
            cx.subscribe_in(agents, window, Self::pick_agents),
            cx.subscribe_in(agents, window, Self::agent_to_nvim),
        ]
    }

    /// What a new window starts with: the server link followed, the links handed to the app
    /// taken, its session started (`named`: an agent was asked for), the status (a redraw on each
    /// change), the settings followed live, and every change of the shell's making its next frame
    /// a real one (`still::changed`).
    fn start(
        named: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Task<()>, Entity<Status>) {
        let link = watch_link(cx);
        Self::take_links(window, cx);
        cx.defer_in(window, move |this, w, cx| this.start_session(named, w, cx));
        let status = cx.new(Status::new);
        super::bar_subs::follow(&status, cx);
        crate::settings::live(window, cx);
        cx.observe_self(|_, _| still::changed()).detach();
        (link, status)
    }

    pub fn new(wanted: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (link, status) = Self::start(wanted.is_some(), window, cx);
        let agents = cx.new(|cx| AgentsView::new(wanted, window, cx));
        crate::hooks::follow(&agents, cx);
        crate::editor::spare::rest(cx);
        crate::calm::keys(cx);
        let column = cx.new(|cx| crate::agentterm::AgentColumn::new(agents.clone(), window, cx));
        let sheet: Box<dyn Sheet> = Box::new(column.clone());
        let (observe, head) = sheet.observe(cx);
        window.focus(&sheet.focus(cx), cx);
        let updater = Self::updater(&agents, window, cx);
        let slot = Slot {
            id: AGENT,
            sheet,
            head,
            _subs: Self::agent_subs(observe, &agents, window, cx),
        };
        Shell {
            agents,
            agent_column: column,
            sheets: vec![slot],
            strip: Strip::default(),
            todo: None,
            terms: Vec::new(),
            editor: None,
            viewer: None,
            pending_search: None,
            viewers: Vec::new(),
            saver: Default::default(),
            overlay: None,
            keys: None,
            again: false,
            shell_due: false,
            glide: Glide::default(),
            snapshots: Default::default(),
            stage_w: None,
            was: AGENT,
            frame_at: None,
            root: cx.focus_handle(),
            link: Link::Connecting,
            bar_parts: Default::default(),
            rail_scroll: Default::default(),
            rail_shown: None,
            rail_drag: None,
            rail_glide: Default::default(),
            rail_hold: None,
            _link: link,
            rail: Part::new(Shell::rail, &status, false, cx),
            bar: Part::new(Shell::bar, &status, true, cx),
            placed: Vec::new(),
            stage: (0.0, 0.0),
            status,
            updater,
            desks: Desks::new(None),
            folder_note: None,
            wheel: Default::default(),
            empty_sel: 0,
            empty_focus: cx.focus_handle(),
            prefix: Default::default(),
            asks: crate::inbox::ahead::Ahead::new(),
        }
    }
}

/// Follows the server link from every stream, keeping the last word.
fn watch_link(cx: &mut Context<Shell>) -> Task<()> {
    let (tx, rx) = futures::channel::mpsc::unbounded();
    client::watch_link(tx);
    crate::feed::feed(rx, cx, |this, up, cx| {
        let link = if up { Link::Up } else { Link::Down };
        if this.link != link {
            this.link = link;
            if up {
                warm_sheets();
            }
            cx.notify();
        }
    })
}

/// The server answers again: the lists its sheets open with, read ahead of their keys.
fn warm_sheets() {
    std::thread::spawn(crate::newtask::view::warm);
    std::thread::spawn(crate::picker::past::warm);
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        if std::mem::take(&mut self.again) {
            crate::asks::frame(window, "shell:again");
        }
        if self.shell_due {
            cx.defer_in(window, |this, window, cx| this.window_shell(window, cx));
        }
        let vp = window.viewport_size();
        let panel = self.keys_follow(cx);
        let panel_w = panel.as_ref().map_or(0.0, |_| size::KEYS_W());
        let stage_w = vp.width / px(1.0) - size::RAIL_W() - panel_w;
        let sheet_h = vp.height / px(1.0) - size::BAR_H() - size::SHEET_MARGIN();
        let (stage, placed) = self.stage_el(stage_w, sheet_h, &theme, window, cx);
        (self.placed, self.stage) = (placed, (stage_w, sheet_h));
        let backdrop = crate::glass::backdrop(theme.dark, theme.backdrop, cx);
        let root = div()
            .track_focus(&self.root)
            .capture_key_down(cx.listener(Self::key))
            .on_modifiers_changed(cx.listener(Self::chooser_mods))
            .on_action(cx.listener(Self::run_in_terminal))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(crate::glass::root_bg(theme.backdrop, theme.dark))
            .children(backdrop)
            .text_color(theme.text)
            .font_family(fonts::SANS)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(still::view(self.rail.clone(), parts::rail_box()))
                    .child(stage)
                    .children(panel),
            )
            .child(still::view(self.bar.clone(), parts::bar_box()))
            .child(self.ring_over(&theme))
            .child(crate::status::bar_agents::work_over(&theme))
            .children(self.overlay.as_ref().map(|o| o.layer(panel_w)))
            .child(crate::calm::hooks().absolute().size_0());
        #[cfg(feature = "live")]
        let root = crate::live::finish(
            crate::live::mark(root, || "window".into()),
            self.glide.moving() || self.snapshots.active(),
        );
        root
    }
}
