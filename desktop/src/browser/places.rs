//! The address bar's history, as iter-864: pages visited in a browser column (the visit log, JSON
//! lines in `$XDG_STATE_HOME/valerie/browser-history.jsonl`, the latest visit per address) and,
//! when imported, Firefox's (firefox.rs), merged newest first with one row per address.

use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

use gpui::{App, Global};

/// Pages kept in the visit log (one per address, the latest visit).
pub const HISTORY_CAP: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub url: String,
    pub title: String,
    /// Unix seconds of the last visit.
    pub t: i64,
}

impl Place {
    pub fn parse(line: &str) -> Option<Place> {
        Place::from_json(&serde_json::from_str(line).ok()?)
    }

    pub fn from_json(v: &serde_json::Value) -> Option<Place> {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let url = s("url");
        let t = v.get("t").and_then(|x| x.as_i64()).unwrap_or(0);
        (!url.is_empty()).then(|| Place {
            title: s("title"),
            url,
            t,
        })
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "url": self.url, "title": self.title, "t": self.t })
    }

    fn line(&self) -> String {
        self.json().to_string()
    }
}

/// The app's history (one per process, every browser column's), kept as a gpui global.
pub struct Places {
    file: Option<PathBuf>,
    /// The visit log, oldest first, one per address.
    own: Vec<Place>,
    /// Lines in the file (it is rewritten past twice the cap).
    lines: usize,
    firefox: Vec<Place>,
    /// Both, newest first, one per address: what the rows are drawn from.
    merged: Vec<Place>,
    /// The Firefox import was started this run.
    pub importing: bool,
}

impl Global for Places {}

/// Only real pages go into the history (and the bookmarks).
pub fn recordable(url: &str) -> bool {
    ["https://", "http://", "file://"]
        .iter()
        .any(|s| url.starts_with(s))
}

/// A file of the app's in `$XDG_STATE_HOME/valerie` (`~/.local/state/valerie`).
pub fn state_file(name: &str) -> Option<PathBuf> {
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state"));
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(home)?;
    Some(state.join("valerie").join(name))
}

impl Places {
    /// The history read from `file` (no file: kept in memory only).
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut p = Places {
            file,
            own: Vec::new(),
            lines: 0,
            firefox: Vec::new(),
            merged: Vec::new(),
            importing: false,
        };
        let text = p
            .file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok());
        for l in text.as_deref().unwrap_or("").lines() {
            p.lines += 1;
            if let Some(place) = Place::parse(l) {
                p.push(place);
            }
        }
        p.merge();
        p
    }

    /// The process's history, read on first use.
    pub fn get(cx: &mut App) -> &mut Places {
        if !cx.has_global::<Places>() {
            cx.set_global(Places::load(state_file("browser-history.jsonl")));
        }
        cx.global_mut::<Places>()
    }

    /// Newest first, one per address.
    pub fn history(&self) -> &[Place] {
        &self.merged
    }

    pub fn set_firefox(&mut self, pages: Vec<Place>) {
        self.firefox = pages;
        self.merge();
    }

    fn push(&mut self, p: Place) {
        if let Some(i) = self.own.iter().position(|h| h.url == p.url) {
            let old = self.own.remove(i);
            // a visit before its title came keeps the title seen before
            let title = if p.title.is_empty() {
                old.title
            } else {
                p.title
            };
            self.own.push(Place { title, ..p });
        } else {
            self.own.push(p);
        }
        if self.own.len() > HISTORY_CAP {
            let cut = self.own.len() - HISTORY_CAP;
            self.own.drain(..cut);
        }
    }

    fn merge(&mut self) {
        let mut all: Vec<&Place> = self.own.iter().chain(&self.firefox).collect();
        all.sort_by_key(|p| std::cmp::Reverse(p.t));
        let mut seen = HashSet::new();
        self.merged = all
            .into_iter()
            .filter(|p| seen.insert(p.url.as_str()))
            .cloned()
            .collect();
    }

    /// A page finished loading or its title came: its latest visit, logged.
    pub fn visit(&mut self, url: &str, title: &str, now: i64) {
        if !recordable(url) {
            return;
        }
        let last = self.own.last();
        if last.is_some_and(|h| h.url == url && h.title == title && now - h.t < 60) {
            return; // the same page again within a minute
        }
        let p = Place {
            url: url.into(),
            title: title.into(),
            t: now,
        };
        self.push(p.clone());
        self.merge();
        self.append(&p);
    }

    fn append(&mut self, p: &Place) {
        let Some(file) = self.file.clone() else {
            return;
        };
        self.lines += 1;
        let r = if self.lines > 2 * HISTORY_CAP {
            self.lines = self.own.len();
            let body: String = self.own.iter().map(|p| p.line() + "\n").collect();
            crate::config::write_atomic(&file, &body)
        } else {
            let dir = file.parent().map(std::fs::create_dir_all);
            dir.unwrap_or(Ok(())).and_then(|_| {
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&file)?;
                writeln!(f, "{}", p.line())
            })
        };
        if let Err(e) = r {
            eprintln!("browser: history: {e}");
        }
    }
}

pub fn now_secs() -> i64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    d.map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("valerie-places-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("h.jsonl")
    }

    fn page(url: &str, title: &str, t: i64) -> Place {
        let (url, title) = (url.into(), title.into());
        Place { url, title, t }
    }

    #[test]
    fn the_log_keeps_the_latest_visit_and_survives_a_restart() {
        let f = tmp("log");
        let mut p = Places::load(Some(f.clone()));
        p.visit("https://a.org/", "A", 100);
        p.visit("https://b.org/", "B", 200);
        p.visit("https://a.org/", "", 300);
        p.visit("about:blank", "", 400);
        let want = vec![
            page("https://a.org/", "A", 300),
            page("https://b.org/", "B", 200),
        ];
        assert_eq!(p.history(), want);
        assert_eq!(Places::load(Some(f.clone())).history(), want);
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    #[test]
    fn firefox_merges_newest_first_one_per_address() {
        let mut p = Places::load(None);
        p.visit("https://a.org/", "A", 100);
        p.set_firefox(vec![
            page("https://f.org/", "F", 150),
            page("https://a.org/", "old", 50),
        ]);
        let urls: Vec<_> = p.history().iter().map(|h| h.url.as_str()).collect();
        assert_eq!(urls, ["https://f.org/", "https://a.org/"]);
        assert_eq!(p.history()[1].title, "A");
    }

    #[test]
    fn iter864_lines_read_back() {
        let p = Place::parse(r#"{"url":"https://zed.dev/","title":"Zed","t":5}"#);
        assert_eq!(p, Some(page("https://zed.dev/", "Zed", 5)));
        assert_eq!(Place::parse("{}"), None);
    }
}
