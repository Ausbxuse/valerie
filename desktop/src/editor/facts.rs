//! A note's document facts at the column's foot (iter-864's docmeta): words, reading time, lines, size on disk and when it was last written ("unsaved" while nvim holds edits); values in the second text colour, units and icons in the third, each value in a fixed width so typing never shifts the row.

use gpui::{Context, Div, Task, div, prelude::*, px};

use super::notes::Notes;
use super::view::EditorView;
use crate::fonts::MONO;
use crate::theme::{Theme, size as sz};

/// One fact: `[icon] value unit`, the value at least `min_ch` characters wide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub icon: Option<&'static str>,
    pub value: String,
    pub unit: String,
    pub min_ch: usize,
}

fn fact(icon: Option<&'static str>, value: String, unit: &str, min_ch: usize) -> Fact {
    let unit = unit.to_string();
    Fact {
        icon,
        value,
        unit,
        min_ch,
    }
}

/// The facts of a note: its `words`, its `lines`, its file's size and write time (seconds) when known,
/// whether nvim holds unsaved edits, and the time now.
pub fn facts(
    (words, n): (u64, u64),
    file: Option<(u64, i64)>,
    unsaved: bool,
    now: i64,
) -> Vec<Fact> {
    let mut v = vec![fact(
        Some("k-text"),
        count(words),
        plural(words, " word", " words"),
        5,
    )];
    if words > 0 {
        let read = words.div_ceil(230).max(1).to_string();
        v.push(fact(None, read, " min read", 2));
    }
    v.push(fact(None, count(n), plural(n, " line", " lines"), 4));
    if let Some((bytes, _)) = file {
        let size = crate::files::listing::human_size(bytes);
        let (value, unit) = size.split_once(' ').unwrap_or((&size, ""));
        v.push(fact(None, value.into(), &format!(" {unit}"), 3));
    }
    let edited = match (unsaved, file) {
        (true, _) => Some("unsaved".to_string()),
        (false, Some((_, t))) => Some(age(t, now)),
        (false, None) => None,
    };
    v.extend(edited.map(|e| fact(Some("pencil"), e, "", 7)));
    v
}

/// The file's size and write time, when it is a file here.
pub fn stat(path: &str) -> Option<(u64, i64)> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let t = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some((m.len(), t.as_secs() as i64))
}

/// `1,842`.
fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn plural(n: u64, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 { one } else { many }
}

/// "just now", "5 min ago", "2 h ago", then the day ("Nov 27", "Nov 27 2024").
pub fn age(t: i64, now: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let d = now - t;
    match d {
        ..60 => "just now".into(),
        60..3600 => format!("{} min ago", d / 60),
        3600..86_400 => format!("{} h ago", d / 3600),
        _ => match (
            Local.timestamp_opt(t, 0).single(),
            Local.timestamp_opt(now, 0).single(),
        ) {
            (Some(a), Some(b)) if a.year() == b.year() => a.format("%b %-d").to_string(),
            (Some(a), _) => a.format("%b %-d %Y").to_string(),
            _ => String::new(),
        },
    }
}

/// The shown file's size and write time, read off the window's thread when nvim shows another
/// file or writes it.
#[derive(Default)]
pub struct OnDisk {
    path: String,
    pub stale: bool,
    found: Option<(u64, i64)>,
    read: Option<Task<()>>,
}

impl EditorView {
    pub(super) fn follow_file(&mut self, cx: &mut Context<Self>) {
        let path = self.notes.path().filter(|_| self.host.is_none());
        let Some(path) = path.map(str::to_owned) else {
            return;
        };
        if !std::mem::take(&mut self.file.stale) && path == self.file.path {
            return;
        }
        if path != self.file.path {
            (self.file.path, self.file.found) = (path.clone(), None);
        }
        let read = cx.background_spawn(async move { stat(&path) });
        self.file.read = Some(cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |v, cx| {
                v.file.found = found;
                cx.notify();
            });
        }));
    }
}

/// The current note's foot row (its `words` and lines); its file's size and age when known.
pub fn foot(count: (u64, u64), notes: &Notes, file: &OnDisk, theme: &Theme) -> Div {
    let buf = notes.buffers.iter().find(|b| b.nr == notes.current);
    let unsaved = buf.is_some_and(|b| b.modified);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_secs() as i64);
    row(&facts(count, file.found, unsaved, now), theme)
}

/// The facts as the column's foot row, at its right.
pub fn row(facts: &[Fact], theme: &Theme) -> Div {
    let ch = sz::BAR_TEXT() * 0.6;
    let item = |f: &Fact| {
        let min = (f.value.chars().count().max(f.min_ch) + f.unit.chars().count()) as f32;
        let words = div()
            .flex()
            .min_w(px(ch * min))
            .child(div().text_color(theme.text_2).child(f.value.clone()))
            .when(!f.unit.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(theme.text_3)
                        .child(f.unit.replace(' ', "\u{a0}")),
                )
            });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(ch * 0.7))
            .children(f.icon.map(|n| {
                let icon = crate::icons::icon(n).size(px(sz::BAR_TEXT() * 1.3));
                icon.text_color(theme.text_3)
            }))
            .child(words)
    };
    div()
        .absolute()
        .bottom_0()
        .right_0()
        .h(px(sz::BAR_H()))
        .px(px(sz::BAR_SIDE()))
        .flex()
        .items_center()
        .gap(px(ch * 1.2))
        .whitespace_nowrap()
        .font_family(MONO)
        .text_size(px(sz::BAR_TEXT()))
        .bg(theme.page)
        .children(facts.iter().map(item))
}

#[cfg(test)]
mod tests {
    use super::{age, facts};

    #[test]
    fn a_note_s_facts() {
        let shown = |f: &[super::Fact]| -> Vec<String> {
            f.iter().map(|f| format!("{}{}", f.value, f.unit)).collect()
        };
        let saved = facts((6, 3), Some((2048, 1000)), false, 1000 + 7200);
        let want = ["6 words", "1 min read", "3 lines", "2.0 KB", "2 h ago"];
        assert_eq!(shown(&saved), want);
        let unsaved = facts((2, 1), None, true, 0);
        assert_eq!(
            shown(&unsaved),
            ["2 words", "1 min read", "1 line", "unsaved"]
        );
        assert_eq!(
            shown(&facts((0, 0), None, false, 0)),
            ["0 words", "0 lines"]
        );
    }

    #[test]
    fn ages_as_the_old_bar_said_them() {
        let cases = [(30, "just now"), (300, "5 min ago"), (7300, "2 h ago")];
        for (d, want) in cases {
            assert_eq!(age(1_000_000 - d, 1_000_000), want, "{d}");
        }
    }
}
