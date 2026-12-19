//! The system bar's right corner (iter-864's bar8): the agents (the working ring, the asking
//! `!`, the finished check, each with its count), the eGPU tag (gold, while this machine's NVIDIA
//! card is awake), then the CPU (load graph; temperature over memory), the network (up over
//! down, only while it moves), the shown agent's context (ring; percent over tokens), the usage (ring; percent over the reset),
//! the battery, and the clock; every number right-aligned in a fixed slot, each module with its
//! tooltip (iter-864's: a card, or a one-line note).

use std::rc::Rc;
use std::time::Instant;

use gpui::{AnyView, App, Div, FontWeight, Hsla, Stateful, Window, div, prelude::*, px};
use valerie_proto::status::Report;
use valerie_proto::{Agent, AgentId};

use super::bar_agents::agents;
use super::cards::{self, Card};
use super::detail::Detail;
use super::egpu::Gpu;
use super::fit::{Compact, Counts, Wid};
use super::format;
use super::machine::{self, Battery, Power, Vitals};
use super::tween::{Eased, FILL, RING};
use super::{Status, card, clock::clock, ring};
use crate::fonts;
use crate::theme::{Theme, size};

/// What the corner shows: the modules kept, the compaction, the theme.
pub type Fit<'a> = (&'a [Wid], Compact, &'a Theme);

/// A value right-aligned in a slot `n` figures of `fig` wide.
pub(super) fn slot(n: usize, fig: f32, c: Hsla, bright: bool) -> Div {
    let weight = if bright {
        FontWeight::MEDIUM
    } else {
        FontWeight::NORMAL
    };
    div()
        .flex()
        .flex_none()
        .justify_end()
        .w(px(n as f32 * fig))
        .text_color(c)
        .font_weight(weight)
}

pub(super) fn sl(n: usize, c: Hsla, bright: bool) -> Div {
    slot(n, size::ST_FIG(), c, bright)
}

fn line(child: Div) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_end()
        .h(px(size::ST_ROW_H()))
        .line_height(px(size::ST_ROW_H()))
        .child(child)
}

/// Two lines, one over the other.
fn column(top: impl IntoElement, bottom: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .text_size(px(size::ST_MOD_FS()))
        .gap(px(size::ST_LINE_GAP()))
        .child(top)
        .child(bottom)
}

/// A module's two-line column.
pub(super) fn col2(top: Div, bottom: Div) -> Div {
    column(line(top), line(bottom))
}

pub(super) type Tip = Box<dyn Fn(&mut Window, &mut App) -> AnyView>;

/// A module, its tooltip `tip` (none when its parts have their own).
pub(super) fn module(id: &'static str, tip: Option<Tip>) -> Stateful<Div> {
    let d = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::ST_INNER()));
    match tip {
        Some(tip) => d.tooltip(tip),
        None => d,
    }
}

#[track_caller]
fn card(make: impl Fn() -> Card + 'static) -> Option<Tip> {
    Some(Box::new(card::tip(make)))
}

pub(super) fn note(text: String) -> Option<Tip> {
    Some(Box::new(card::note(text)))
}

/// The CPU module: the graph and the temperature open the CPU's card, the memory line its own.
fn cpu(v: Vitals, d: &Rc<Detail>, s: &Status, t: &Theme) -> Stateful<Div> {
    let (spark, e) = (&s.spark, &s.eased);
    let hot = v.temp.is_some_and(|c| machine::temp_level(c) == 2);
    let line_c = if hot { t.status().crit } else { t.bar_fg };
    let graph = ring::graph(spark.to_vec(), line_c, t.bar_fg.opacity(0.12));
    let temp = v.temp.map(|c| {
        let s = t.status();
        let tc = [s.ok, s.warn, s.crit][machine::temp_level(c)];
        sl(3, tc, true).child(e.roll("temp", format!("{}°", c.clamp(0, 99)), size::ST_FS()))
    });
    let full = v.mem.is_some_and(|(u, total)| u * 100 >= total.max(1) * 95);
    let mem_c = if full { t.status().crit } else { t.bar_muted };
    let mem = sl(4, mem_c, false).children(v.mem.map(|(used, _)| {
        div()
            .flex()
            .child(format::gib(used).to_string())
            .child(div().opacity(0.8).child("G"))
    }));
    let (dc, busy, sys) = (d.clone(), spark.clone(), s.sys_spark.clone());
    let cpu_card = move || cards::cpu_card(&v, &dc, &busy, &sys);
    let dm = d.clone();
    let mem_card = move || cards::mem_card(&v, &dm);
    let temp = line(temp.unwrap_or_else(|| sl(3, mem_c, false)));
    let graph = div().id("st-graph").flex_none().child(graph);
    module("st-cpu", None)
        .child(graph.tooltip(card::tip(cpu_card.clone())))
        .child(column(
            temp.id("st-temp").tooltip(card::tip(cpu_card)),
            line(mem).id("st-mem").tooltip(card::tip(mem_card)),
        ))
}

fn net(v: Vitals, d: Rc<Detail>, t: &Theme) -> Stateful<Div> {
    let (rx, tx) = v.net.unwrap_or_default();
    let row = |arrow: &'static str, bps: u64| {
        let rate = format::bytes(bps);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::ST_ARROW_GAP()))
            .child(sl(1, t.bar_muted, false).child(arrow))
            // iter-864: the rate and its "/s" as one word ("5.4K/s"), only the arrow apart
            .child(
                div()
                    .flex()
                    .flex_none()
                    .child(sl(4, t.bar_fg, true).child(rate))
                    .child(sl(2, t.bar_muted, false).child("/s")),
            )
    };
    let tip = card(move || cards::net_card(&d));
    module("st-net", tip).child(col2(row("↑", tx), row("↓", rx)))
}

fn context(
    shown: Option<&AgentId>,
    report: &Report,
    e: &Eased,
    t: &Theme,
) -> Option<Stateful<Div>> {
    let m = report.meter(shown?).filter(|m| m.context > 0)?;
    let (used, max) = (m.context, m.window.max(1));
    let pct = format::pct(used, max);
    let hot = pct >= size::CTX_HOT;
    let track = t.bar_fg.opacity(0.12);
    let arc = if hot { t.mark_need } else { t.bar_muted };
    let f = e.slide("ctx", used as f32 / max as f32, RING, Instant::now());
    let ring = ring::ring(f, arc, 0.0, t.bar_muted, track);
    let top = sl(5, if hot { t.mark_need } else { t.bar_fg }, true).child(e.roll(
        "ctx",
        format!("{pct}%"),
        size::ST_FS(),
    ));
    let bottom = sl(5, t.bar_muted, false).child(format::tokens(used));
    Some(
        module("st-ctx", note(cards::ctx_tip(used, max)))
            .child(ring)
            .child(col2(top, bottom)),
    )
}

fn usage(report: &Report, now: i64, e: &Eased, t: &Theme) -> Option<Stateful<Div>> {
    let u = report.usage?;
    let five = u.five_hour?;
    let week = u.week.map_or(0.0, |w| w.used_pct / 100.0);
    let crit = five.used_pct >= 95.0;
    let (arc, num) = if crit {
        (t.status().crit, t.status().crit)
    } else {
        (t.blue, t.bar_fg)
    };
    let track = t.bar_fg.opacity(0.12);
    let f = e.slide("usage", five.used_pct / 100.0, RING, Instant::now());
    let ring = ring::ring(f, arc, week, t.bar_muted, track);
    let top =
        sl(4, num, true).child(e.roll("usage", format!("{:.0}%", five.used_pct), size::ST_FS()));
    let reset = (five.resets_at > 0).then(|| format::left(five.resets_at, now));
    let bottom = sl(4, t.bar_muted, false).children(reset);
    Some(
        module(
            "st-usage",
            card(move || cards::usage_card(&u, chrono::Local::now().timestamp())),
        )
        .child(ring)
        .child(col2(top, bottom)),
    )
}

/// The battery lying, then the percent over the draw (iter-864's: red under 10 % unless
/// charging; the watts dim, red from 30 W while discharging).
fn battery(b: Battery, v: Vitals, d: Rc<Detail>, fit: Fit, s: &Status) -> Stateful<Div> {
    let (e, t) = (&s.eased, fit.2);
    let c = if b.low() { t.status().crit } else { t.bar_fg };
    let f = e.slide("bat", b.pct as f32 / 100.0, FILL, Instant::now());
    let cell = ring::battery(f, t.bar_muted, c);
    let pct = sl(4, c, true).justify_start().child(format!("{}%", b.pct));
    let heavy = b.power == Power::Discharging && b.watts.is_some_and(|w| w >= 30.0);
    let wc = if heavy { t.status().crit } else { t.bar_muted };
    let watts = format::watts(&b).filter(|_| fit.1.bat_detail);
    let how = sl(4, wc, false).justify_start().children(watts);
    module("st-bat", card(move || cards::bat_card(&v, &d)))
        .child(cell)
        .child(col2(pct, how))
}

/// The eGPU tag (iter-864's): "GPU" in a 1 px gold outline, its note the card's state.
fn egpu_tag(t: &Theme) -> Stateful<Div> {
    div()
        .id("st-gpu")
        .flex()
        .flex_none()
        .items_center()
        .px(px(3.0))
        .py(px(1.0))
        .border(px(size::EGPU_BORDER()))
        .border_color(t.yellow)
        .rounded(px(size::EGPU_RADIUS()))
        .text_size(px(size::EGPU_FS()))
        .line_height(px(size::EGPU_FS()))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.yellow)
        .child(
            div()
                .flex_none()
                .mr(px(0.15 * size::EGPU_FS()))
                .child("GPU"),
        )
        .tooltip(card::note(cards::gpu_tip(Gpu::Awake)))
}

/// The corner, left to right: the modules `vis` keeps (status/fit.rs `wants` says which exist),
/// the battery's watts only while the compaction has room for them.
pub fn right(list: &[Agent], shown: Option<&AgentId>, status: &Status, fit: Fit) -> Div {
    let (vis, _, t) = fit;
    super::bar_agents::unplace();
    let on = |w: Wid| vis.contains(&w);
    let (report, e) = (&status.report, &status.eased);
    let now = chrono::Local::now().timestamp();
    let (v, d) = (status.vitals, &status.detail);
    let agents = on(Wid::Agents).then(|| agents(Counts::of(list, report), e, t));
    let bat = v.battery.filter(|_| on(Wid::Bat));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::ST_GROUP_GAP()))
        .font_family(fonts::MONO)
        .whitespace_nowrap()
        .text_color(t.bar_muted)
        .children(agents)
        .children(on(Wid::Gpu).then(|| egpu_tag(t)))
        .children(on(Wid::Cpu).then(|| cpu(v, d, status, t)))
        .children(on(Wid::Net).then(|| net(v, d.clone(), t)))
        .children(context(shown, report, e, t).filter(|_| on(Wid::Ctx)))
        .children(usage(report, now, e, t).filter(|_| on(Wid::Usage)))
        .children(bat.map(|b| battery(b, v, d.clone(), fit, status)))
        .child(clock(e, t))
}
