//! One tab's page: its id in the shared host, address, title, icon, newest frame, and what the
//! page last reported (a text input focused, loading, find's count).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use browser_wire::Id;
use gpui::{Image, RenderImage, Task};

/// The view sent to CEF: CSS px and the device scale.
pub type Sent = Option<(u32, u32, f32)>;

#[derive(Default)]
pub struct Page {
    pub id: Id,
    pub url: String,
    pub title: String,
    pub icon: Option<Arc<Image>>,
    pub frame: Option<Arc<RenderImage>>,
    pub sent: Rc<Cell<Sent>>,
    /// A text input in the page has the focus: keys are the page's, not vimium's.
    pub editable: bool,
    pub loading: bool,
    /// Find in page: the match shown and how many (1-based).
    pub found: Option<(i32, i32)>,
    pub events: Option<Task<()>>,
}

impl Page {
    pub fn new(url: String) -> Self {
        Page {
            url,
            ..Page::default()
        }
    }

    /// The tile letter while there is no icon: the host's first letter, upper case.
    pub fn letter(&self) -> char {
        let rest = self.url.split_once("://").map_or(&*self.url, |(_, r)| r);
        let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        let host = host.strip_prefix("www.").unwrap_or(host);
        host.chars()
            .find(|c| c.is_alphanumeric())
            .map_or('\u{b7}', |c| c.to_ascii_uppercase())
    }
}

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn tile_letters() {
        let l = |u: &str| Page::new(u.into()).letter();
        assert_eq!(l("https://www.docs.rs/serde"), 'D');
        assert_eq!(l("http://localhost:8080/"), 'L');
        assert_eq!(l("about:blank"), 'A');
        assert_eq!(l(""), '\u{b7}');
    }
}
