//! The rail of windows: one tile per window, top to bottom, its agent's monogram, under it a pip
//! per column but the agent's (the shown window's focused column bright), and its agent's state
//! dot. The shown window's tile is inverted; `rail_list` draws them.

use gpui::{App, Div, Hsla, Stateful, WeakEntity, Window, px};
use valerie_proto::Agent;
use valerie_proto::status::Report;

use super::rail::{mark, monograms, with_alert};
use super::rail_list::{Shown, rail};
use super::strip::{AGENT, Strip};
use super::view::Shell;
use crate::term::hostname::short;
use crate::theme::{Theme, size};

/// What a window's tile shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub mono: String,
    pub name: String,
    /// The columns but the agent's; the focused one's place among them.
    pub pips: usize,
    pub bright: Option<usize>,
    pub current: bool,
    /// Its agent's running subagents (the bar under the pips).
    pub subs: Option<valerie_proto::status::Subs>,
}

/// A window's tile for its agent (`None`: gone from the list), its monogram and strip.
pub fn tile_of(agent: Option<&Agent>, mono: String, strip: &Strip, current: bool) -> Tile {
    let cols: Vec<_> = strip.ids().filter(|id| *id != AGENT).collect();
    let focused = strip.focused();
    let name = agent.map_or_else(String::new, |a| a.name.clone());
    Tile {
        mono,
        name,
        pips: cols.len(),
        bright: current
            .then(|| cols.iter().position(|id| *id == focused))
            .flatten(),
        current,
        subs: None,
    }
}

/// Each window's monogram from its agent's name (none without one) and machine.
fn named_monos(names: &[Option<&str>], machines: &[String]) -> Vec<Option<String>> {
    let named: Vec<(&str, &str)> = (names.iter().zip(machines))
        .filter_map(|(n, m)| Some(((*n)?, m.as_str())))
        .collect();
    let mut monos = monograms(&named).into_iter();
    names.iter().map(|n| n.and_then(|_| monos.next())).collect()
}

/// A tile's name tip, with its machine when that isn't this one ("valkrie · hub1").
fn tip(name: String, machine: &str, here: &str) -> String {
    match machine != here && !name.is_empty() {
        true => format!("{name} · {machine}"),
        false => name,
    }
}

impl Shell {
    /// The rail of windows.
    pub(super) fn desk_rail(
        &mut self,
        report: &Report,
        shell: WeakEntity<Shell>,
        h: f32,
        window: &mut Window,
        cx: &App,
    ) -> Stateful<Div> {
        let state = self.agents.read(cx).state();
        if let Some(open) = state.open.clone() {
            self.desks.set_agent(open);
        }
        let list = &state.list;
        let theme = Theme::current(window);
        let agent_of = |d: &super::desks::Desk<_>| {
            let id = d.agent.as_ref()?;
            list.iter().find(|a| a.id() == *id)
        };
        // each window's agent remembered as seen: its tile keeps the name once the agent ends
        for a in self.desks.list().iter().filter_map(agent_of) {
            let seen = (a.name.clone(), a.cwd.clone());
            if self.saver.known.get(&a.id()) != Some(&seen) {
                self.saver.known.insert(a.id(), seen);
            }
        }
        let known = &self.saver.known;
        let gone = |d: &super::desks::Desk<_>| known.get(d.agent.as_ref()?);
        let found: Vec<Option<&Agent>> = self.desks.list().iter().map(agent_of).collect();
        // live and gone agents alike by name, so a gone "deks" keeps its own letters
        let names: Vec<Option<&str>> = (self.desks.list().iter().zip(&found))
            .map(|(d, a)| {
                a.map(|a| a.name.as_str())
                    .or_else(|| gone(d).map(|(n, _)| n.as_str()))
            })
            .collect();
        let machines = self.sessions();
        let here = short(&crate::term::link::this_machine());
        let monos = named_monos(&names, &machines);
        let at = self.desks.at();
        let listed = self.rail_windows();
        let tiles: Vec<(usize, Tile, Option<Hsla>)> =
            (self.desks.list().iter().zip(found).enumerate())
                .map(|(i, (d, agent))| {
                    let strip = if i == at { &self.strip } else { d.park.strip() };
                    let mono = tile_mono(i, monos[i].clone(), (&d.name, &d.dir));
                    let dot = agent.and_then(|a| mark(a, report, &theme));
                    let dot = with_alert(dot, d.alert, &theme);
                    let mut tile = tile_of(agent, mono, strip, i == at);
                    tile.subs = agent.and_then(|a| report.meter(&a.id())?.subs.clone());
                    let was = agent
                        .is_none()
                        .then(|| gone(d).map(|(name, _)| name.clone()));
                    let unlisted = was
                        .flatten()
                        .or_else(|| agent.is_none().then(|| d.dir.clone())?);
                    let name = d.name.clone().or(unlisted).unwrap_or(tile.name);
                    tile.name = tip(name, &machines[i], &here);
                    (i, tile, dot)
                })
                .filter(|(i, ..)| listed.contains(i))
                .collect();
        let shown = tiles.iter().position(|(i, ..)| *i == at);
        self.rail_scrolled(shown, tiles.len(), h);
        rail(
            self.glide_rail(tiles, window, cx),
            shell,
            &self.rail_scroll,
            h,
            &theme,
        )
    }

    /// The rail's scroll over `n` tiles in `h`: the `shown` window's tile brought into view when
    /// it changes (a wheel over the rail stays), and no further than the last tile (what `rail`
    /// shifts must not add room).
    fn rail_scrolled(&mut self, shown: Option<usize>, n: usize, h: f32) {
        if self.rail_shown != shown {
            self.rail_shown = shown;
            if let Some(ix) = shown {
                let mut at = self.rail_scroll.offset();
                at.y = px(-into_view(ix, -f32::from(at.y), h));
                self.rail_scroll.set_offset(at);
            }
        }
        let mut off = self.rail_scroll.offset();
        let end = (n as f32 * step() + size::TILE_GAP() - h).max(0.0);
        if f32::from(-off.y) > end {
            off.y = px(-end);
            self.rail_scroll.set_offset(off);
        }
    }

    /// The tiles at their places plus their glides; a frame more while any moves. A drag let go
    /// outside the rail is over.
    fn glide_rail(
        &mut self,
        tiles: Vec<(usize, Tile, Option<Hsla>)>,
        window: &mut Window,
        cx: &App,
    ) -> Vec<Shown> {
        if !cx.has_active_drag() {
            self.rail_drag = None;
        }
        let ids: Vec<u64> = tiles
            .iter()
            .map(|(i, ..)| self.desks.list()[*i].id())
            .collect();
        let now = std::time::Instant::now();
        let drag = self.rail_drag.as_ref();
        if self.rail_glide.aim(&ids, drag, step(), now) {
            crate::asks::frame(window, "deskrail");
        }
        let held = drag.and_then(|d| d.ids.get(d.from).copied());
        let shown = tiles
            .into_iter()
            .zip(ids)
            .map(|((i, tile, mark), id)| Shown {
                i,
                tile,
                mark,
                dy: self.rail_glide.offset(id),
                held: held == Some(id),
            });
        shown.collect()
    }
}

/// Window `i`'s monogram: from the name it was given, else its agent's letters (`named`), else
/// its folder's; a window whose name gives no letters (`~`) shows its number (iter-864).
fn tile_mono(
    i: usize,
    named: Option<String>,
    (name, dir): (&Option<String>, &Option<String>),
) -> String {
    let mono = match (named, dir) {
        _ if let Some(name) = name => dir_mono(name),
        (Some(m), _) => m,
        (None, Some(dir)) => dir_mono(dir),
        (None, None) => String::new(),
    };
    if mono.is_empty() {
        (i + 1).to_string()
    } else {
        mono
    }
}

/// The rail's scroll that shows tile `ix` whole in a list `h` high (`list_h`), a gap over and
/// under it (a dot overhangs its tile): `at` when it already does.
fn into_view(ix: usize, at: f32, h: f32) -> f32 {
    let top = ix as f32 * step();
    let foot = top + step() + size::TILE_GAP();
    at.min(top).max(foot - h).max(0.0)
}

/// The scroll `at` as drawn: at the nearest whole tile, so while the rail scrolls no tile is cut
/// at its top or foot, nor the dot over a tile's corner.
pub(super) fn whole(at: f32) -> f32 {
    (at / step()).round() * step()
}

pub(super) fn step() -> f32 {
    size::TILE() + size::TILE_GAP()
}

/// The height of the tiles' list in `room`: whole tiles only, so none is cut at the rail's foot.
pub(super) fn list_h(room: f32) -> f32 {
    ((room - size::TILE_GAP()) / step()).floor().max(1.0) * step() + size::TILE_GAP()
}

/// A window without an agent: its directory's name, four letters.
fn dir_mono(dir: &str) -> String {
    let name = dir.trim_end_matches('/').rsplit('/').next().unwrap_or(dir);
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .take(4)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::Status;

    #[test]
    fn a_tile_out_of_view_scrolls_in_with_its_margin() {
        let h = list_h(400.0);
        let whole = |x: f32| (super::whole(x) - x).abs() < 0.01;
        assert!(h <= 400.0 && 400.0 - h < step() && whole(h - size::TILE_GAP()));
        assert_eq!(into_view(0, 300.0, h), 0.0, "the first: the top");
        assert_eq!(into_view(5, step(), h), step(), "in view: nothing moves");
        let at = into_view(20, 0.0, h);
        assert!(at > 0.0 && whole(at), "down by whole tiles: none cut");
        assert_eq!(into_view(8, 600.0, h), 8.0 * step(), "back up to it");
    }

    #[test]
    fn pips_for_the_columns_but_the_agents() {
        let agent = Agent {
            host: String::new(),
            pid: 1,
            name: "nix-config".into(),
            cwd: "/".into(),
            status: Status::Idle,
            last: Vec::new(),
        };
        let mut strip = Strip::default();
        let none = tile_of(Some(&agent), "nixc".into(), &strip, true);
        assert_eq!(
            (none.mono.as_str(), none.pips, none.bright),
            ("nixc", 0, None)
        );
        let first = strip.open(0.5);
        strip.open(0.5);
        strip.focus(first);
        assert_eq!(
            tile_of(Some(&agent), "nixc".into(), &strip, true).bright,
            Some(0)
        );
        let parked = tile_of(None, String::new(), &strip, false);
        assert_eq!(
            (parked.mono.as_str(), parked.pips, parked.bright),
            ("", 2, None)
        );
    }
}
