//! The sheet's search (`/`), without gpui: which settings match the words typed, the matched
//! parts of a text, and the groups the sheet shows (the page's, or each page's matches).

use std::ops::Range;

use super::pages::{PAGES, Page, Setting};

#[derive(Default)]
pub struct Search {
    /// The field has the keys.
    pub on: bool,
    pub query: String,
}

/// One group on screen.
pub struct Shown {
    pub title: Option<&'static str>,
    pub desc: Option<&'static str>,
    pub rows: Vec<&'static Setting>,
}

impl Search {
    /// Whether results are shown instead of a page.
    pub fn active(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// The groups on screen while `page` is the chosen one.
    pub fn shown(&self, page: Page) -> Vec<Shown> {
        if !self.active() {
            let group = |g: &'static super::pages::Group| Shown {
                title: g.title,
                desc: g.desc,
                rows: g.rows.iter().collect(),
            };
            return page.groups().iter().map(group).collect();
        }
        let found = PAGES.into_iter().map(|p| Shown {
            title: Some(p.title()),
            desc: None,
            rows: p.rows().filter(|s| matches(s, p, &self.query)).collect(),
        });
        found.filter(|g| !g.rows.is_empty()).collect()
    }

    /// The matched parts of `text`, when searching.
    pub fn hits(&self, text: &str) -> Vec<Range<usize>> {
        hits(text, &self.query)
    }
}

/// Every word of `q` is in the setting's title, key, description, variable or page's name.
pub fn matches(s: &Setting, page: Page, q: &str) -> bool {
    let hay = [s.title, &s.path(), s.desc, s.env, page.title()].join(" ");
    let hay = hay.to_lowercase();
    q.split_whitespace()
        .all(|w| hay.contains(&w.to_lowercase()))
}

/// Where the words of `q` are in `text`, in order, overlaps joined.
fn hits(text: &str, q: &str) -> Vec<Range<usize>> {
    let low = text.to_lowercase();
    if low.len() != text.len() {
        return Vec::new(); // case folding moved bytes: no highlight rather than a wrong one
    }
    let words = q.split_whitespace().map(str::to_lowercase);
    let at = words.flat_map(|w| {
        let found = low.match_indices(&w).map(|(i, m)| i..i + m.len());
        found.collect::<Vec<_>>()
    });
    let mut all: Vec<Range<usize>> = at.collect();
    all.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in all {
        match out.last_mut() {
            Some(l) if r.start <= l.end => l.end = l.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(q: &str) -> Vec<(Option<&'static str>, Vec<&'static str>)> {
        let search = Search {
            on: true,
            query: q.into(),
        };
        let each = search.shown(Page::Terminal).into_iter();
        each.map(|g| (g.title, g.rows.iter().map(|s| s.title).collect()))
            .collect()
    }

    #[test]
    fn finds_settings_on_every_page() {
        assert_eq!(titles(" "), [(Some("Alerts"), vec!["Long command after"])]);
        let opacity = vec!["Window opacity", "Under text"];
        assert_eq!(titles("glass OPACITY"), [(Some("Glass"), opacity)]);
        let zoom = (Some("Browser and media"), vec!["Page zoom"]);
        assert_eq!(titles("browser.zoom"), [zoom], "by its key");
        let theme = (Some("Appearance"), vec!["Theme"]);
        assert_eq!(titles("valerie_theme"), [theme], "by its variable");
        assert!(titles("zzz").is_empty());
    }

    #[test]
    fn marks_the_matched_words() {
        assert_eq!(hits("Page zoom, page", "page oom"), [0..4, 6..9, 11..15]);
        assert_eq!(hits("aaab b", "aa aab b"), [0..4, 5..6]);
        assert!(hits("Page", "").is_empty());
    }
}
