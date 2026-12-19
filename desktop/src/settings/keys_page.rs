//! The Keys page drawn (iter-864's table): the filter bar, then by section each action with its chords as keycaps, where it works or what else binds the
//! chord, and whether the chord is the user's own.

use gpui::{AnyElement, Context, Div, FontWeight, Hsla, Stateful, div, prelude::*, px, relative};

use super::draw::{CHIP, line, well};
use super::keyrows::KeyRow;
use super::{SettingsView, Wait};
use crate::fonts::MONO;
use crate::icons::icon;
use crate::keys::bind::Bound;
use crate::keys::local::cap;
use crate::picker::actions;
use crate::theme::Theme;
use crate::theme::size::dp;

/// `alt+shift+q` as keycaps: `Alt` `Shift` `Q`.
fn words(b: &Bound) -> Vec<String> {
    let mods = [
        (b.ctrl, "Ctrl"),
        (b.alt, "Alt"),
        (b.shift, "Shift"),
        (b.platform, "Super"),
    ];
    let held = mods.into_iter().filter(|m| m.0).map(|m| m.1.to_string());
    let key = match b.key.chars().count() {
        1 => b.key.to_uppercase(),
        _ => cap(&b.key),
    };
    held.chain([key]).collect()
}

fn keycaps(b: &Bound, t: &Theme) -> Div {
    let key = |w: String| {
        div()
            .h(px(dp(15.0)))
            .min_w(px(dp(15.0)))
            .px(px(dp(4.0)))
            .rounded(px(CHIP()))
            .bg(t.text.opacity(0.13))
            .border_b_1()
            .border_color(t.text.opacity(0.18))
            .flex()
            .items_center()
            .justify_center()
            .font_family(MONO)
            .text_size(px(dp(8.8)))
            .text_color(t.text_2)
            .child(w)
    };
    let row = div().flex_none().flex().items_center().gap(px(dp(3.0)));
    row.children(words(b).into_iter().map(key))
}

/// A table line: action, chord, where, source.
fn table_row(cells: [Div; 4], t: &Theme) -> Div {
    let [action, chord, place, source] = cells;
    let cell = |d: Div, w: f32| {
        d.w(relative(w))
            .flex_none()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
    };
    div()
        .h(px(dp(24.0)))
        .flex_none()
        .flex()
        .items_center()
        .px(px(dp(8.0)))
        .border_b_1()
        .border_color(line(t))
        .text_size(px(dp(10.2)))
        .child(cell(action, 0.30))
        .child(cell(chord, 0.36))
        .child(cell(place, 0.24))
        .child(source.flex_1().min_w_0().whitespace_nowrap())
}

fn action_row(r: &KeyRow, on: bool, t: &Theme) -> Div {
    let chords = div().flex().items_center().gap(px(dp(8.0)));
    let chords = match r.chords.is_empty() {
        true => chords.text_color(t.text_3).child("—"),
        false => chords.children(r.chords.iter().map(|c| keycaps(c, t))),
    };
    let place = match r.clashes.first() {
        Some(e) => div()
            .pr(px(dp(8.0)))
            .truncate()
            .text_color(t.yellow)
            .child(format!("also {}: {}", e.place, e.what)),
        None => div().text_color(t.text_2).child("everywhere"),
    };
    let source = match r.changed {
        true => div().child("yours"),
        false => div().text_color(t.text_3).child("default"),
    };
    let name = div().child(actions::name(r.binding.action));
    let small = |d: Div| d.text_size(px(dp(9.4)));
    table_row([name, chords, small(place), small(source)], t).when(on, |d| {
        d.bg(t.pick_sel)
            .rounded(px(CHIP()))
            .border_color(gpui::transparent_black())
    })
}

/// A filter that counts its rows.
fn chip(label: &'static str, (n, ink): (usize, Hsla), on: bool, t: &Theme) -> Stateful<Div> {
    let n = div()
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink)
        .child(n.to_string());
    div()
        .id(label)
        .h(px(dp(22.0)))
        .px(px(dp(9.0)))
        .rounded(px(CHIP()))
        .border_1()
        .border_color(if on { t.accent } else { line(t) })
        .when(on, |d| d.bg(t.pick_sel))
        .flex()
        .items_center()
        .gap(px(dp(5.0)))
        .text_size(px(dp(9.2)))
        .text_color(t.text_2)
        .child(label)
        .child(n)
}

impl SettingsView {
    /// The filter (or the chord waited for), the chord search, and the changed and clashing rows
    /// counted; a click does what their keys do.
    fn keys_bar(
        &self,
        (changed, clashes): (usize, usize),
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let k = &self.keys;
        let on = |f: fn(&mut Self)| {
            cx.listener(move |v: &mut Self, _: &gpui::ClickEvent, _, cx| {
                f(v);
                v.row = 0;
                cx.notify();
            })
        };
        let chordish = self.wait != Wait::None || k.found.is_some();
        let typing = on(|v| (v.keys.typing, v.keys.found) = (true, None));
        let field = self.keys_field(typing, chordish, t);
        let by_chord = div()
            .id("keys-by-chord")
            .on_click(on(|v| (v.wait, v.keys.typing) = (Wait::Search, false)))
            .size(px(dp(24.0)))
            .rounded(px(CHIP()))
            .border_1()
            .border_color(line(t))
            .bg(if chordish { t.pick_sel } else { well(t) })
            .flex()
            .items_center()
            .justify_center()
            .child(icon("keyboard").size(px(dp(12.0))).text_color(t.text_2));
        let warn = if clashes > 0 { t.yellow } else { t.text };
        let changed = chip("Changed", (changed, t.text), k.changed, t);
        let clashing = chip("Clashes", (clashes, warn), k.clashes, t);
        div()
            .flex()
            .items_center()
            .gap(px(dp(6.0)))
            .mb(px(dp(10.0)))
            .child(field)
            .child(by_chord)
            .child(changed.on_click(on(|v| v.keys.changed = !v.keys.changed)))
            .child(clashing.on_click(on(|v| v.keys.clashes = !v.keys.clashes)))
    }

    /// The filter field: its words (the query, the chord found, or what a wait asks for) with a
    /// caret while it takes keys, under a search or keyboard mark (`chordish`).
    fn keys_field(
        &self,
        on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
        chordish: bool,
        t: &Theme,
    ) -> Stateful<Div> {
        let k = &self.keys;
        let focused = k.typing || self.wait != Wait::None;
        let caret = div().w(px(1.5)).h(px(dp(12.0))).bg(t.accent);
        let text = match (self.wait, &k.found) {
            (Wait::Record, _) => div().child("Press the new chord"),
            (Wait::Search, _) => div().child("Press a chord"),
            (_, Some(f)) => keycaps(f, t),
            _ if k.query.is_empty() && !k.typing => {
                div().text_color(t.text_3).child("Filter by name")
            }
            _ => div().child(k.query.clone()),
        };
        let mark = if chordish { "keyboard" } else { "search" };
        let mark = icon(mark).size(px(dp(11.0))).text_color(t.text_3);
        div()
            .id("keys-filter")
            .on_click(on_click)
            .flex_1()
            .h(px(dp(24.0)))
            .rounded(px(CHIP()))
            .bg(well(t))
            .border_1()
            .border_color(if focused { t.accent } else { line(t) })
            .flex()
            .items_center()
            .gap(px(dp(6.0)))
            .px(px(dp(8.0)))
            .text_size(px(dp(10.0)))
            .child(mark)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(1.0))
                    .child(text)
                    .children(focused.then_some(caret)),
            )
    }

    /// The page's items, and the focused row's among them.
    pub(super) fn keys_page(&self, t: &Theme, cx: &mut Context<Self>) -> (Vec<AnyElement>, usize) {
        let (rows, changed, clashes) = super::keyrows::rows(&self.keys, &self.ext);
        let head = ["Action", "Chord", "Where", "Source"].map(|h| div().child(h));
        let head = table_row(head, t)
            .h(px(dp(20.0)))
            .text_size(px(dp(8.8)))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t.text_3);
        let bar = self.keys_bar((changed, clashes), t, cx);
        let mut out = vec![bar.into_any_element(), head.into_any_element()];
        let (mut section, mut at) = ("", 0);
        for (i, r) in rows.iter().enumerate() {
            if r.binding.section != section {
                section = r.binding.section;
                let title = div()
                    .h(px(dp(22.0)))
                    .flex()
                    .items_end()
                    .px(px(dp(8.0)))
                    .pb(px(dp(4.0)))
                    .text_size(px(dp(8.8)))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_2);
                out.push(title.child(section).into_any_element());
            }
            if i == self.row {
                at = out.len();
            }
            out.push(action_row(r, i == self.row, t).into_any_element());
        }
        if rows.is_empty() {
            let none = div().py(px(dp(24.0))).flex().justify_center();
            out.push(
                none.text_color(t.text_3)
                    .child("No action")
                    .into_any_element(),
            );
        }
        (out, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::bind;

    #[test]
    fn a_chord_is_one_keycap_a_key() {
        let caps = |s| words(&bind::parse(s).unwrap()).join(" ");
        assert_eq!(caps("alt+shift+q"), "Alt Shift Q");
        assert_eq!(caps("ctrl+enter"), "Ctrl Enter");
    }
}
