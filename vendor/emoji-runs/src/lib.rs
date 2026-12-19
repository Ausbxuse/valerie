//! Which parts of a string are drawn as colour emoji.
//!
//! Font fallback alone picks the wrong font for some emoji: a text font that
//! happens to carry a glyph (DejaVu Sans has 😀 and ❤) wins over the colour emoji
//! font. So the text system sends every colour-emoji grapheme cluster to the emoji
//! font itself, and `colour_ranges` says which clusters those are, following the
//! presentation rules of UTS #51:
//!
//! * a character with `Emoji_Presentation=Yes` (😀 👍) is colour;
//! * a text-default character (❤ ✔ ☺) is colour only with VS16 (U+FE0F), or with a
//!   skin-tone modifier;
//! * VS15 (U+FE0E) asks for text, even after an emoji-default character;
//! * keycaps (`1` U+FE0F U+20E3), flags (two regional indicators), tag sequences
//!   (🏴 + tags), ZWJ sequences and skin tones are one cluster each, judged by the
//!   rules above, so the whole sequence goes to the emoji font together.

use std::ops::Range;

use unicode_properties::{EmojiStatus, UnicodeEmoji};
use unicode_segmentation::UnicodeSegmentation;

const VS15: char = '\u{fe0e}';
const VS16: char = '\u{fe0f}';
const KEYCAP: char = '\u{20e3}';
const ZWJ: char = '\u{200d}';

fn is_modifier(c: char) -> bool {
    matches!(c, '\u{1f3fb}'..='\u{1f3ff}')
}

fn emoji_default(c: char) -> bool {
    matches!(
        c.emoji_status(),
        EmojiStatus::EmojiPresentation
            | EmojiStatus::EmojiPresentationAndModifierBase
            | EmojiStatus::EmojiPresentationAndEmojiComponent
            | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent
    )
}

/// Whether one grapheme cluster is shown as a colour emoji.
pub fn is_colour(cluster: &str) -> bool {
    let mut chars = cluster.chars();
    let Some(first) = chars.next() else { return false };
    if first.is_ascii() {
        // keycaps: 0-9 # * with U+20E3 (normally `1` VS16 U+20E3)
        return matches!(first, '0'..='9' | '#' | '*') && cluster.contains(KEYCAP);
    }
    let second = chars.next();
    if second == Some(VS15) {
        return false;
    }
    if !first.is_emoji_char() {
        return false;
    }
    if second == Some(VS16) || emoji_default(first) {
        return true;
    }
    // ☝🏽 (text default + skin tone), or a ZWJ sequence whose later parts are
    // emoji (the parts after a ZWJ decide when the first is text default)
    let rest = &cluster[first.len_utf8()..];
    rest.chars().any(is_modifier)
        || rest.contains(ZWJ) && rest.chars().any(|c| c == VS16 || (emoji_default(c) && !is_modifier(c)))
}

/// Byte ranges of `text` drawn as colour emoji, merged where they touch, ascending.
pub fn colour_ranges(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    // ASCII alone is never emoji (a keycap needs U+20E3)
    if text.is_ascii() {
        return out;
    }
    for (i, g) in text.grapheme_indices(true) {
        if !is_colour(g) {
            continue;
        }
        let r = i..i + g.len();
        match out.last_mut() {
            Some(last) if last.end == r.start => last.end = r.end,
            _ => out.push(r),
        }
    }
    out
}

/// Whether `text` holds any colour emoji (cheap for ASCII).
pub fn has_colour(text: &str) -> bool {
    !text.is_ascii() && text.graphemes(true).any(is_colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clusters(text: &str) -> Vec<&str> {
        colour_ranges(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn presentation_defaults_and_selectors() {
        assert!(is_colour("\u{1f600}"), "😀 is emoji by default");
        assert!(is_colour("\u{1f44d}"), "👍");
        assert!(!is_colour("\u{2764}"), "bare ❤ is text by default");
        assert!(is_colour("\u{2764}\u{fe0f}"), "❤️ with VS16");
        assert!(!is_colour("\u{2764}\u{fe0e}"), "❤︎ with VS15");
        assert!(is_colour("\u{2714}\u{fe0f}"), "✔️");
        assert!(!is_colour("\u{2714}"), "✔");
        assert!(!is_colour("\u{1f600}\u{fe0e}"), "VS15 asks for text even on an emoji default");
        assert!(!is_colour("\u{263a}"), "☺");
        assert!(is_colour("\u{263a}\u{fe0f}"), "☺️");
        assert!(is_colour("\u{231a}"), "⌚ is emoji by default");
    }

    #[test]
    fn sequences() {
        assert!(is_colour("\u{1f44d}\u{1f3fd}"), "👍🏽 skin tone");
        assert!(is_colour("\u{261d}\u{1f3fd}"), "☝🏽 text default + skin tone");
        assert!(is_colour("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"), "👨‍👩‍👧");
        assert!(is_colour("\u{1f1ef}\u{1f1f5}"), "🇯🇵");
        assert!(is_colour("1\u{fe0f}\u{20e3}"), "1️⃣");
        assert!(is_colour("#\u{20e3}"), "#⃣ without VS16");
        assert!(is_colour("\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}"), "🏴 tag sequence");
        assert!(is_colour("\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}"), "🏳️‍🌈");
        assert!(is_colour("\u{26f9}\u{200d}\u{2640}\u{fe0f}"), "⛹‍♀️ (text default first, VS16 later)");
    }

    #[test]
    fn plain_text_is_not_emoji() {
        for s in ["a", "1", "#", "*", "界", "q\u{303}", "\u{2122}", "\u{a9}", "\u{2194}", "\u{e0b0}", " ", "\u{2500}"] {
            assert!(!is_colour(s), "{s:?}");
        }
        assert!(colour_ranges("plain ascii text").is_empty());
        assert!(colour_ranges("日本語のテキスト ✓ © ™").is_empty());
        assert!(!has_colour("abc 界") && has_colour("a \u{1f600}"));
    }

    #[test]
    fn ranges_cover_whole_clusters_and_merge() {
        let t = "a\u{1f600}\u{2764}\u{fe0f} \u{2764} \u{2764}\u{fe0e} \u{1f44d}\u{1f3fd}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} \u{1f1ef}\u{1f1f5} 1\u{fe0f}\u{20e3} \u{2714}\u{fe0f}!";
        assert_eq!(
            clusters(t),
            [
                "\u{1f600}\u{2764}\u{fe0f}",
                "\u{1f44d}\u{1f3fd}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
                "\u{1f1ef}\u{1f1f5}",
                "1\u{fe0f}\u{20e3}",
                "\u{2714}\u{fe0f}",
            ]
        );
        // two flags side by side stay two flags (RI pairs), in one merged range
        let flags = "\u{1f1ef}\u{1f1f5}\u{1f1fa}\u{1f1f8}";
        assert_eq!(colour_ranges(flags), std::slice::from_ref(&(0..flags.len())));
        // ranges are on char boundaries
        for r in colour_ranges(t) {
            assert!(t.is_char_boundary(r.start) && t.is_char_boundary(r.end));
        }
    }
}
