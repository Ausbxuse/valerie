//! The emoji scope (Super-., iter-864's emoji picker over the `emojis` crate: Unicode CLDR names and gemoji shortcodes): the recent emoji first, then every one in Unicode order, a row reading `🔥  fire` with its shortcodes dim, so a name or a shortcode finds it.

use super::item::{Go, Item, Kind};
use super::recent;

/// Recent emoji kept (iter-864's `RECENT_CAP`).
const RECENT: usize = 24;
const RECENT_FILE: &str = "emoji-recent";

/// One emoji's row; `recent` says so at its end.
fn item(e: &emojis::Emoji, recent: bool) -> Item {
    let label = format!("{}  {}", e.as_str(), e.name());
    let codes: Vec<&str> = e.shortcodes().collect();
    let go = Go::Emoji(e.as_str().to_owned());
    let mut it = Item::new(Kind::Emoji, label, codes.join("  "), go);
    if recent {
        it.trail = "recent".into();
    }
    it
}

/// The recent emoji first (each once), then the rest; skin tones left to the base emoji.
pub fn rows_after(recent: &[String]) -> Vec<Item> {
    let known = recent.iter().filter_map(|r| emojis::get(r));
    let mut out: Vec<Item> = known.map(|e| item(e, true)).collect();
    let base = |e: &&emojis::Emoji| e.skin_tone().is_none_or(|t| t == emojis::SkinTone::Default);
    let fresh = emojis::iter()
        .filter(base)
        .filter(|e| !recent.iter().any(|r| r == e.as_str()));
    out.extend(fresh.map(|e| item(e, false)));
    out
}

/// Every row, the recent ones (this machine's list) first.
pub fn rows() -> Vec<Item> {
    rows_after(&recent::read(RECENT_FILE))
}

/// `emoji` was typed: it goes first next time.
pub fn remember(emoji: &str) {
    recent::push(RECENT_FILE, emoji, RECENT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picker::rank::Query;

    #[test]
    fn the_recent_come_first_once_and_a_name_or_shortcode_finds_one() {
        let r = rows_after(&["🔥".into(), "🙂".into()]);
        assert_eq!(r[0].go, Go::Emoji("🔥".into()));
        assert_eq!(
            (r[0].label.as_str(), r[0].trail.as_str()),
            ("🔥  fire", "recent")
        );
        let fires = r.iter().filter(|i| i.go == Go::Emoji("🔥".into())).count();
        assert_eq!(fires, 1);
        assert!(r.len() > 1500, "{}", r.len());
        let first = |q: &str| {
            let ranked = Query::new(q).rank(&r);
            r[ranked.rows[0]].go.clone()
        };
        assert_eq!(first(":thumbs up"), Go::Emoji("👍".into()));
        assert_eq!(first(":tada"), Go::Emoji("🎉".into()));
    }
}
