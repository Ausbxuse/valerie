//! Text for the page: typed addresses made URLs, JS string literals, the profile's per-host zoom dropped.

/// Chromium remembers a page zoom per host in the profile's `Preferences`
/// (`partition.per_host_zoom_levels`), and the host sets its own zoom from
/// `browser.zoom` × the window scale on top of what it finds there: the level
/// saved from the last run applied on top of the new one, so a restarted
/// column's pages came up 1.6 × too big (0.8 on a 2× output: 100 CSS px drew
/// 256 device px, not 160; 2026-12-07). The host drops that key from the
/// profile before CEF reads it. `None`: nothing to drop (or not JSON).
pub fn strip_host_zoom(prefs: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(prefs).ok()?;
    let part = v.get_mut("partition")?.as_object_mut()?;
    part.remove("per_host_zoom_levels")?;
    if part.is_empty() {
        v.as_object_mut()?.remove("partition");
    }
    serde_json::to_string(&v).ok()
}

/// Text that is safe inside a JavaScript string literal (for [`Cmd::Js`]).
pub fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// What the bar shows for a typed URL: a URL with a scheme is kept, a bare host
/// (`docs.rs`, `localhost:8080`) gets `https://` (`http://` for localhost), a
/// path gets `file://`, and anything else becomes a search.
pub fn normalize_url(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return "about:blank".into();
    }
    let lower = s.to_ascii_lowercase();
    for scheme in [
        "http://",
        "https://",
        "file://",
        "about:",
        "data:",
        "chrome://",
        "view-source:",
    ] {
        if lower.starts_with(scheme) {
            return s.to_string();
        }
    }
    if s.starts_with('/') || s.starts_with("~/") {
        let p = if let Some(rest) = s.strip_prefix("~/") {
            format!("{}/{rest}", std::env::var("HOME").unwrap_or_default())
        } else {
            s.to_string()
        };
        return format!("file://{p}");
    }
    let host = s.split(['/', '?', '#']).next().unwrap_or("");
    let bare = host.split(':').next().unwrap_or("");
    let looks_like_host = !s.contains(char::is_whitespace)
        && (bare == "localhost"
            || bare.parse::<std::net::Ipv4Addr>().is_ok()
            || (bare.contains('.') && !bare.starts_with('.') && !bare.ends_with('.')));
    if looks_like_host {
        let scheme = if bare == "localhost" || bare.starts_with("127.") {
            "http"
        } else {
            "https"
        };
        return format!("{scheme}://{s}");
    }
    let q: String = s
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("https://duckduckgo.com/?q={q}")
}

#[cfg(test)]
mod host_zoom_tests {
    use super::strip_host_zoom;

    #[test]
    fn saved_zoom_levels_go_the_rest_stays() {
        let saved = r#"{"profile":{"x":1},"partition":{"per_host_zoom_levels":{"x":{"duckduckgo.com":{"zoom_level":2.577883012912497}}},"other":2}}"#;
        let out: serde_json::Value =
            serde_json::from_str(&strip_host_zoom(saved).unwrap()).unwrap();
        assert_eq!(
            out,
            serde_json::json!({"profile":{"x":1},"partition":{"other":2}})
        );
        // an emptied partition goes too; nothing to drop is None (the file is not rewritten)
        let only = r#"{"partition":{"per_host_zoom_levels":{}},"profile":{}}"#;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&strip_host_zoom(only).unwrap()).unwrap(),
            serde_json::json!({"profile":{}})
        );
        assert_eq!(strip_host_zoom(r#"{"profile":{}}"#), None);
        assert_eq!(strip_host_zoom("not json"), None);
    }
}
