//! The address bar's rows, as iter-864's (Firefox's matching): the typed text to visit or search,
//! then a few bookmarks, then history pages, newest first, each holding every typed word in its
//! title or address, one row per address;
//! how a row shows its address and time; and the keys that move the pick.

use super::places::Place;

/// History rows under the typed text; before typing ("Recent"), fewer.
pub const MAX_ROWS: usize = 10;
pub const MAX_RECENT: usize = 8;
/// Bookmarks in the mixed list: before typing; with typed words.
const MARKS_RECENT: usize = 2;
const MARKS_TYPED: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// The typed text: a search (DuckDuckGo) or an address to visit.
    Go {
        text: String,
        url: String,
        search: bool,
    },
    Page(Place),
    /// A bookmark (a star where a page shows its time).
    Mark(Place),
}

impl Row {
    pub fn url(&self) -> &str {
        match self {
            Row::Go { url, .. } => url,
            Row::Page(p) | Row::Mark(p) => &p.url,
        }
    }
}

/// The rows for `query` ("": the recent pages).
pub fn rows(query: &str, marks: &[Place], history: &[Place]) -> Vec<Row> {
    let w = words(query);
    let mut out = Vec::new();
    if !w.is_empty() {
        let url = browser_wire::normalize_url(query);
        let search = url.starts_with("https://duckduckgo.com/?q=");
        let text = query.trim().to_string();
        out.push(Row::Go { text, url, search });
    }
    let max = out.len() + if w.is_empty() { MAX_RECENT } else { MAX_ROWS };
    let n_marks = if w.is_empty() {
        MARKS_RECENT
    } else {
        MARKS_TYPED
    };
    let hit = |p: &&Place| matches(&w, &p.title, &p.url);
    let mut seen = std::collections::HashSet::new();
    let marks = marks
        .iter()
        .filter(hit)
        .filter(|p| seen.insert(p.url.clone()));
    out.extend(marks.take(n_marks).cloned().map(Row::Mark));
    let pages = history
        .iter()
        .filter(hit)
        .filter(|p| seen.insert(p.url.clone()));
    let room = max.saturating_sub(out.len());
    out.extend(pages.take(room).cloned().map(Row::Page));
    out
}

/// The query's words, lower case (ASCII folding keeps byte offsets).
pub fn words(q: &str) -> Vec<String> {
    q.split_whitespace()
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

/// Every word in the title or the address.
pub fn matches(words: &[String], title: &str, url: &str) -> bool {
    let (t, u) = (title.to_ascii_lowercase(), url.to_ascii_lowercase());
    words
        .iter()
        .all(|w| t.contains(w.as_str()) || u.contains(w.as_str()))
}

/// Byte ranges of `text` to draw bold: every occurrence of every word, merged.
pub fn spans(text: &str, words: &[String]) -> Vec<(usize, usize)> {
    let low = text.to_ascii_lowercase();
    let mut r: Vec<(usize, usize)> = Vec::new();
    for w in words.iter().filter(|w| !w.is_empty()) {
        r.extend(low.match_indices(w.as_str()).map(|(s, m)| (s, s + m.len())));
    }
    r.sort();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (s, e) in r {
        match out.last_mut() {
            Some(l) if s <= l.1 => l.1 = l.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

/// An address as the list shows it: no `https://`, no `www.`, no lone trailing `/`.
pub fn display_url(url: &str) -> String {
    let s = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let s = s.unwrap_or(url);
    let s = s.strip_prefix("www.").unwrap_or(s);
    s.strip_suffix('/')
        .filter(|r| !r.contains('/'))
        .unwrap_or(s)
        .to_string()
}

/// When a page was visited, Firefox-short: `now`, `5 min`, `2 h` (today), `yesterday`,
/// `12 Oct`, `12 Oct 2025`.
pub fn when(t: i64, now: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let d = (now - t).max(0);
    if d < 3600 {
        return if d < 60 {
            "now".into()
        } else {
            format!("{} min", d / 60)
        };
    }
    let (Some(a), Some(b)) = (
        Local.timestamp_opt(t, 0).single(),
        Local.timestamp_opt(now, 0).single(),
    ) else {
        return String::new();
    };
    match (b.date_naive() - a.date_naive()).num_days() {
        0 => format!("{} h", d / 3600),
        1 => "yesterday".into(),
        _ if a.year() == b.year() => a.format("%-d %b").to_string(),
        _ => a.format("%-d %b %Y").to_string(),
    }
}

/// The pick after a key (`↓` `Tab` `Ctrl-n` down, `↑` `Shift-Tab` `Ctrl-p` up; up from the
/// first row: none), or None when the key doesn't move it.
pub fn step(
    key: &str,
    ctrl: bool,
    shift: bool,
    sel: Option<usize>,
    n: usize,
) -> Option<Option<usize>> {
    let down = match (key, ctrl) {
        ("down", false) | ("n", true) => true,
        ("tab", false) => !shift,
        ("up", false) | ("p", true) => false,
        _ => return None,
    };
    Some(match down {
        true => (n > 0).then(|| sel.map_or(0, |i| (i + 1).min(n - 1))),
        false => sel.and_then(|i| i.checked_sub(1)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, title: &str, t: i64) -> Place {
        let (url, title) = (url.into(), title.into());
        Place { url, title, t }
    }

    #[test]
    fn typing_narrows_to_pages_with_every_word() {
        let h = [
            page(
                "https://ryanjuckett.com/damped-springs",
                "Damped Springs",
                3,
            ),
            page(
                "https://en.wikipedia.org/wiki/Spring_(device)",
                "Spring (device) - Wikipedia",
                2,
            ),
            page("https://zed.dev/", "Zed", 1),
        ];
        assert_eq!(rows("", &[], &h).len(), 3);
        let r = rows("spr DEV", &[], &h);
        assert_eq!(r.len(), 2);
        assert!(matches!(&r[0], Row::Go { search: true, .. }));
        assert_eq!(r[1].url(), "https://en.wikipedia.org/wiki/Spring_(device)");
        assert!(matches!(
            &rows("zed.dev", &[], &h)[0],
            Row::Go { search: false, .. }
        ));
        let many: Vec<_> = (0..20)
            .map(|i| page(&format!("https://a.org/{i}"), "", i))
            .collect();
        assert_eq!(rows("", &[], &many).len(), MAX_RECENT);
        assert_eq!(rows("a.org", &[], &many).len(), 1 + MAX_ROWS);
    }

    #[test]
    fn a_few_bookmarks_come_first_and_their_pages_once() {
        let marks: Vec<_> = (0..4)
            .map(|i| page(&format!("https://m.org/{i}"), "", i))
            .collect();
        let h = [
            page("https://m.org/0", "", 9),
            page("https://h.org/", "", 8),
        ];
        let r = rows("", &marks, &h);
        let kinds: Vec<_> = r.iter().map(|r| matches!(r, Row::Mark(_))).collect();
        assert_eq!(kinds, [true, true, false], "m.org/0 once, as a bookmark");
        assert_eq!(rows("m.org", &marks, &h).len(), 1 + MARKS_TYPED);
        let urls: Vec<_> = rows("", &marks[..1], &h)
            .iter()
            .map(|r| r.url().to_string())
            .collect();
        assert_eq!(urls, ["https://m.org/0", "https://h.org/"]);
    }

    #[test]
    fn words_are_bold_where_they_occur() {
        assert_eq!(spans("Damped Springs", &words("spr")), vec![(7, 10)]);
        assert_eq!(
            spans("react-spring.dev/spr", &words("spr sp")),
            vec![(6, 9), (17, 20)]
        );
        assert!(spans("x", &[]).is_empty());
    }

    #[test]
    fn addresses_and_times_as_firefox_shows_them() {
        assert_eq!(
            display_url("https://www.react-spring.dev/"),
            "react-spring.dev"
        );
        assert_eq!(display_url("https://docs.rs/gpui/"), "docs.rs/gpui/");
        let now = 1_764_590_000;
        assert_eq!(when(now - 10, now), "now");
        assert_eq!(when(now - 300, now), "5 min");
        assert_eq!(when(now - 86_400 * 50, now).split(' ').count(), 2);
    }

    #[test]
    fn keys_move_the_pick() {
        let table = [
            ("down", false, false, None, Some(Some(0))),
            ("tab", false, false, Some(0), Some(Some(1))),
            ("tab", false, true, Some(1), Some(Some(0))),
            ("n", true, false, Some(2), Some(Some(2))),
            ("up", false, false, Some(0), Some(None)),
            ("p", true, false, Some(2), Some(Some(1))),
            ("x", false, false, Some(1), None),
        ];
        for (key, ctrl, shift, sel, want) in table {
            assert_eq!(step(key, ctrl, shift, sel, 3), want, "{key}");
        }
    }
}
