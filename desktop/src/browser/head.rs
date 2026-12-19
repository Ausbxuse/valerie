//! The browser column's header, as iter-864's: the mode word (NORM, INSR while a text input has
//! the keys, HINT, CMND while the field is open), the page's address without its scheme
//! (`en.wikipedia.org/wiki/Main_Page`), and at the right end find's count (`2 / 9`, with the
//! query once the field closed) or "loading".

use super::view::BrowserView;
use crate::shell::column::{Header, State, Tint};

/// `https://www.docs.rs/serde/latest` → `docs.rs/serde/latest`; other schemes whole.
pub fn shown_url(url: &str) -> String {
    for scheme in ["https://", "http://"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            let rest = rest.strip_prefix("www.").unwrap_or(rest);
            return rest.strip_suffix('/').unwrap_or(rest).to_string();
        }
    }
    url.to_string()
}

impl BrowserView {
    pub fn header(&self) -> Header {
        let mode = if self.field.is_some() {
            "CMND"
        } else if self.hints {
            "HINT"
        } else if self.tab.editable {
            "INSR"
        } else {
            "NORM"
        };
        let state = match self.tab.found {
            Some((c, n)) if self.field.is_some() => Some(format!("{c} / {n}")),
            Some((c, n)) if !self.query.is_empty() => Some(format!("/{} {c} / {n}", self.query)),
            _ if self.tab.loading => Some("loading".to_string()),
            _ => None,
        };
        Header {
            caps: Vec::new(),
            mode,
            place: shown_url(&self.tab.url),
            state: state.map(|text| State {
                text,
                tint: Tint::Plain,
            }),
            ..Header::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shown_url;

    #[test]
    fn addresses_as_shown() {
        let cases = [
            (
                "https://en.wikipedia.org/wiki/Main_Page",
                "en.wikipedia.org/wiki/Main_Page",
            ),
            ("https://www.docs.rs/", "docs.rs"),
            ("http://localhost:8080/a?b=1", "localhost:8080/a?b=1"),
            ("about:blank", "about:blank"),
        ];
        for (url, want) in cases {
            assert_eq!(shown_url(url), want);
        }
    }
}
