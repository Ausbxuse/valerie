//! The bookmarks `Ctrl-d` makes, as iter-864's: a JSON list of pages in
//! `$XDG_STATE_HOME/valerie/browser-bookmarks.json` (the old app's file, read as is), shown in
//! the address bar with a star; `Ctrl-d` again on a bookmarked page removes it.

use std::path::PathBuf;

use gpui::{App, Global};

use super::places::{Place, recordable, state_file};

pub struct Bookmarks {
    file: Option<PathBuf>,
    /// Oldest first, one per address.
    marks: Vec<Place>,
}

impl Global for Bookmarks {}

impl Bookmarks {
    /// The bookmarks in `file` (no file: kept in memory only).
    pub fn load(file: Option<PathBuf>) -> Self {
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        let list: Vec<serde_json::Value> = text
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let marks = list.iter().filter_map(Place::from_json).collect();
        Bookmarks { file, marks }
    }

    /// The process's bookmarks, read on first use.
    pub fn get(cx: &mut App) -> &mut Bookmarks {
        if !cx.has_global::<Bookmarks>() {
            cx.set_global(Bookmarks::load(state_file("browser-bookmarks.json")));
        }
        cx.global_mut::<Bookmarks>()
    }

    /// Newest first.
    pub fn list(&self) -> Vec<Place> {
        self.marks.iter().rev().cloned().collect()
    }

    /// `Ctrl-d`: bookmarks the page, or (already one) removes it; Some(true): now bookmarked,
    /// None: not a page that can be bookmarked.
    pub fn toggle(&mut self, url: &str, title: &str, now: i64) -> Option<bool> {
        if !recordable(url) {
            return None;
        }
        let on = match self.marks.iter().position(|b| b.url == url) {
            Some(i) => {
                self.marks.remove(i);
                false
            }
            None => {
                let (url, title) = (url.to_string(), title.to_string());
                self.marks.push(Place { url, title, t: now });
                true
            }
        };
        self.save();
        Some(on)
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let list: Vec<_> = self.marks.iter().map(Place::json).collect();
        let body = serde_json::to_string_pretty(&list).unwrap_or_else(|_| "[]".into());
        let dir = file.parent().map(std::fs::create_dir_all);
        let r = dir.unwrap_or(Ok(()));
        if let Err(e) = r.and_then(|_| crate::config::write_atomic(file, &body)) {
            eprintln!("browser: bookmarks: {e}");
        }
    }
}

/// What `Ctrl-d` says, iter-864's words.
pub fn toggled_note(on: Option<bool>, url: &str, title: &str) -> String {
    let name = match title.is_empty() {
        true => super::addr::display_url(url),
        false => title.to_string(),
    };
    match on {
        None => "nothing to bookmark here".into(),
        Some(true) => format!("bookmarked {name}"),
        Some(false) => format!("bookmark removed: {name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_d_toggles_and_the_file_reads_back() {
        let d = std::env::temp_dir().join(format!("valerie-marks-{}", std::process::id()));
        let f = d.join("browser-bookmarks.json");
        let mut b = Bookmarks::load(Some(f.clone()));
        assert_eq!(b.toggle("https://a.org/", "A", 1), Some(true));
        assert_eq!(b.toggle("https://b.org/x", "", 2), Some(true));
        assert_eq!(b.toggle("about:blank", "", 3), None);
        let urls = |b: &Bookmarks| b.list().into_iter().map(|p| p.url).collect::<Vec<_>>();
        assert_eq!(
            urls(&Bookmarks::load(Some(f.clone()))),
            ["https://b.org/x", "https://a.org/"]
        );
        assert_eq!(b.toggle("https://a.org/", "A", 4), Some(false));
        assert_eq!(urls(&Bookmarks::load(Some(f.clone()))), ["https://b.org/x"]);
        assert_eq!(
            toggled_note(Some(true), "https://b.org/x", ""),
            "bookmarked b.org/x"
        );
        assert_eq!(
            toggled_note(Some(false), "https://a.org/", "A"),
            "bookmark removed: A"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn iter864s_file_reads() {
        let d = std::env::temp_dir().join(format!("valerie-marks-old-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("b.json");
        std::fs::write(&f, r#"[{"url":"https://zed.dev/","title":"Zed","t":5}]"#).unwrap();
        assert_eq!(Bookmarks::load(Some(f)).list()[0].title, "Zed");
        let _ = std::fs::remove_dir_all(d);
    }
}
