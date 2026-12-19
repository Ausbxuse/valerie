//! Where a column works, as its header writes it.

use gpui::{Div, div, prelude::*, px};

use crate::theme::{Theme, size};

/// A path from `~`, split before its last part: ("~/src/public/", "valerie").
pub fn place(path: &str, home: &str) -> (String, String) {
    let shown = match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_owned(),
    };
    match shown.rfind('/') {
        Some(at) if at + 1 < shown.len() => (shown[..=at].to_owned(), shown[at + 1..].to_owned()),
        _ => (String::new(), shown),
    }
}

/// Where the column works, from `~`: the parents quiet, the last part in ink, then the unsaved
/// file's green dot.
pub fn path_el(at: &str, unsaved: bool, theme: &Theme) -> Div {
    let home = std::env::var("HOME").unwrap_or_default();
    let (dir, last) = place(at, &home);
    div()
        .flex()
        .items_center()
        .min_w_0()
        .overflow_hidden()
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(theme.text_2)
                .child(dir),
        )
        .child(div().flex_none().text_color(theme.text).child(last))
        .when(unsaved, |p| {
            p.child(
                div()
                    .flex_none()
                    .ml(px(size::UNSAVED_GAP()))
                    .size(px(size::UNSAVED_DOT()))
                    .rounded_full()
                    .bg(theme.status().add),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn paths_from_home_with_the_last_part_apart() {
        for (path, want) in [
            ("/home/u/src/valerie", ("~/src/", "valerie")),
            ("/home/u", ("", "~")),
            ("/home/user2/x", ("/home/user2/", "x")),
            ("/srv/", ("", "/srv/")),
            ("", ("", "")),
        ] {
            let got = place(path, "/home/u");
            assert_eq!((got.0.as_str(), got.1.as_str()), want, "{path}");
        }
    }
}
