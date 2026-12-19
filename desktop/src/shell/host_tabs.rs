//! The system bar's host tabs (iter-864's host sessions): one pill per machine of the hub, its
//! name and a state dot for its agents (orange one asks, else blue one works, else green all done;
//! red the machine lost, grey connecting), the shown window's machine raised.

use gpui::{App, Div, FontWeight, Hsla, Window, div, prelude::*, px};
use valerie_proto::{Agent, Host, Status};

use super::bars::Link;
use crate::term::hostname::short;
use crate::theme::{Theme, shadows, size};

/// A tab's state dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    Up,
    Connecting,
    Down,
    Work,
    /// One of its agents asks (needs the user).
    Asks,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub name: String,
    pub dot: Dot,
    pub current: bool,
}

/// Where the tabs' machines come from: this one's name, the hub's list (the hub first), the
/// agents' machines and each window's session with whether its agent works, short names.
pub struct Sources<'a> {
    pub here: &'a str,
    pub hosts: &'a [Host],
    pub agents: &'a [Agent],
    pub sessions: &'a [(String, bool)],
}

/// The tabs (iter-864's host sessions): this machine first, then the hub's machines, then any
/// agent's or window's machine not listed. `current` the shown window's machine (this one when
/// none); `link` the hub's, on its tab; this machine is always up.
pub fn tabs(src: &Sources, current: Option<&str>, link: Link) -> Vec<Tab> {
    let listed = src.hosts.iter().map(|h| short(&h.name));
    let named = (src.agents.iter().map(|a| a.host.as_str()))
        .filter(|h| !h.is_empty())
        .map(short);
    let mut names = vec![src.here.to_owned()];
    let windows = src.sessions.iter().map(|(s, _)| s.clone());
    for name in listed.chain(named).chain(windows) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let hub = src.hosts.first().map(|h| short(&h.name));
    let hub = hub.or_else(|| names.get(1).cloned());
    let current = current.unwrap_or(src.here);
    let up = |name: &str| {
        (src.hosts.iter())
            .find(|h| short(&h.name) == name)
            .is_none_or(|h| h.up)
    };
    let tab = |name: String| {
        let shown = current == name;
        // the machine's agents: one asking wins, else one working
        let on = |status| {
            (src.agents.iter()).any(|a| a.status == status && short(&a.host) == name)
                || (name == src.here
                    && src
                        .agents
                        .iter()
                        .any(|a| a.status == status && a.host.is_empty()))
        };
        let (asks, busy) = (on(Status::Waiting), on(Status::Busy));
        let link = match () {
            _ if name == src.here => Link::Up,
            _ if hub.as_deref() == Some(name.as_str()) => link,
            _ if up(&name) => Link::Up,
            _ => Link::Down,
        };
        let dot = match link {
            Link::Down => Dot::Down,
            Link::Connecting => Dot::Connecting,
            Link::Up if asks => Dot::Asks,
            Link::Up if busy => Dot::Work,
            Link::Up => Dot::Up,
        };
        Tab {
            name,
            dot,
            current: shown,
        }
    };
    names.into_iter().map(tab).collect()
}

fn dot_colour(dot: Dot, t: &Theme) -> Hsla {
    match dot {
        Dot::Up => t.status().term,
        Dot::Connecting => t.bar_muted,
        Dot::Down => t.status().del,
        Dot::Work => t.status().work,
        Dot::Asks => t.mark_need,
    }
}

/// The tabs' width: each tab's number and name as shaped (`text`: (number, name) px), its
/// padding, dot and gaps; `names` false: number and dot only (a narrow bar).
pub fn tabs_w(text: &[(f32, f32)], names: bool) -> f32 {
    let one = |(num, name): &(f32, f32)| {
        let name = if names {
            size::HOST_TAB_IN() + name
        } else {
            0.0
        };
        2.0 * size::HOST_TAB_PAD() + num + size::HOST_TAB_IN() + name + size::HOST_TAB_DOT()
    };
    let gaps = text.len().saturating_sub(1) as f32 * size::HOST_TAB_GAP();
    text.iter().map(one).sum::<f32>() + gaps
}

/// The tabs in a row, as the bar's left (iter-864 `session_tabs_el`): every tab a chip, its
/// number dim, its name (unless `names` is off: a narrow bar), its dot; the shown one a card,
/// the others a faint fill. A click on one runs `on_go` with its place.
pub fn row(
    tabs: &[Tab],
    names: bool,
    on_go: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    t: &Theme,
) -> Div {
    let tab = |(i, tab): (usize, &Tab)| {
        let on_go = on_go.clone();
        div()
            .id(("host-tab", i))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::HOST_TAB_IN()))
            .h(px(size::HOST_TAB_H()))
            .px(px(size::HOST_TAB_PAD()))
            .rounded(px(size::CHIP_RADIUS()))
            .text_color(if tab.current { t.bar_fg } else { t.bar_muted })
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .map(|d| match tab.current {
                true => d.bg(t.bar_card.0).shadow(shadows(&t.bar_card.1)),
                false => (d.bg(t.bar_fg.opacity(size::TILE_FILL)))
                    .hover(|d| d.bg(t.bar_fg.opacity(size::TILE_FILL_HOVER))),
            })
            .child(
                div()
                    .relative()
                    .top(px(size::on_baseline(
                        size::HOST_TAB_NUM(),
                        size::BAR_TEXT(),
                    )))
                    .text_size(px(size::HOST_TAB_NUM()))
                    .text_color(t.text_3)
                    .child((i + 1).to_string()),
            )
            .when(names, |d| d.child(tab.name.clone()))
            .child(
                div()
                    .flex_none()
                    .size(px(size::HOST_TAB_DOT()))
                    .rounded_full()
                    .bg(dot_colour(tab.dot, t)),
            )
            .on_click(move |_, window, cx| on_go(i, window, cx))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::HOST_TAB_GAP()))
        .children(tabs.iter().enumerate().map(tab))
}

#[cfg(test)]
mod tests {
    use super::{Dot, Link, Sources, tabs};
    use valerie_proto::{Agent, Host, Status};

    fn host(name: &str, up: bool) -> Host {
        Host {
            name: name.into(),
            up,
        }
    }

    fn agent(host: &str, status: Status) -> Agent {
        Agent {
            host: host.into(),
            pid: 1,
            name: String::new(),
            cwd: String::new(),
            status,
            last: Vec::new(),
        }
    }

    fn src<'a>(
        hosts: &'a [Host],
        agents: &'a [Agent],
        sessions: &'a [(String, bool)],
    ) -> Sources<'a> {
        Sources {
            here: "desk",
            hosts,
            agents,
            sessions,
        }
    }

    #[test]
    fn this_machine_first_then_the_hubs() {
        let hosts = [
            host("hub1", true),
            host("gpu-001", true),
            host("old", false),
        ];
        let busy = [
            agent("gpu-001", Status::Busy),
            agent("hub1", Status::Busy),
            agent("desk", Status::Busy),
        ];
        // the windows: desk's agent and gpu-001's work, hub1's (shown) too
        let windows =
            [("desk", true), ("hub1", true), ("gpu-001", true)].map(|(s, b)| (s.into(), b));
        let got = tabs(&src(&hosts, &busy, &windows), Some("hub1"), Link::Up);
        let dots: Vec<_> = got
            .iter()
            .map(|t| (t.name.as_str(), t.dot, t.current))
            .collect();
        assert_eq!(
            dots,
            [
                ("desk", Dot::Work, false),
                ("hub1", Dot::Work, true),
                ("gpu-001", Dot::Work, false),
                ("old", Dot::Down, false)
            ]
        );
        let lost = tabs(&src(&hosts, &[], &[]), None, Link::Connecting);
        let got: Vec<_> = lost.iter().map(|t| (t.dot, t.current)).collect();
        assert_eq!(got[..2], [(Dot::Up, true), (Dot::Connecting, false)]);
    }

    #[test]
    fn the_agents_and_windows_machines_before_the_hub_lists_any() {
        let list = [
            agent("hub1", Status::Idle),
            agent("hub1.ts.net", Status::Busy),
        ];
        let sessions = [("desk".to_string(), false), ("gpu-001".to_string(), false)];
        let got = tabs(&src(&[], &list, &sessions), None, Link::Down);
        let got: Vec<_> = got.iter().map(|t| (t.name.as_str(), t.dot)).collect();
        assert_eq!(
            got,
            [("desk", Dot::Up), ("hub1", Dot::Down), ("gpu-001", Dot::Up)]
        );
    }
}
