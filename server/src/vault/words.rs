//! A Home.md line's grammar, as valkrie's server (`md.rs`) and the phone (`Markdown.kt`,
//! `Times.kt`) read it: the list mark and box before the words, the Obsidian Tasks dates and
//! repeat mark after them. Pure.

use std::ops::Range;

use valerie_proto::vault::LineKind;

/// A task's box (`^\s*[-*+] \[([ xX])\]`, the phone's `TASK`): whether it is ticked.
pub fn task(raw: &str) -> Option<bool> {
    let s = raw
        .trim_start()
        .strip_prefix(['-', '*', '+'])?
        .strip_prefix(" [")?;
    let (mark, rest) = s.split_at_checked(1)?;
    let boxed = rest.starts_with(']') && matches!(mark, " " | "x" | "X");
    boxed.then_some(mark != " ")
}

/// A Markdown heading's level and title.
pub fn heading(raw: &str) -> Option<(usize, &str)> {
    let s = raw.trim();
    let level = s.bytes().take_while(|&b| b == b'#').count();
    let rest = &s[level..];
    let titled = (1..=6).contains(&level) && rest.starts_with([' ', '\t']);
    titled.then(|| (level, rest.trim()))
}

pub fn kind(raw: &str) -> LineKind {
    if task(raw).is_some() {
        LineKind::Todo
    } else if raw.trim().is_empty() {
        LineKind::Blank
    } else if heading(raw).is_some() {
        LineKind::Heading
    } else if raw.trim_start().starts_with(['-', '*', '+']) {
        LineKind::Note
    } else {
        LineKind::Text
    }
}

/// The list mark and box (`  - [ ] `): `^\s*(?:[-*+]|\d+[.)])\s+` then `\[[ xX]\]\s*`, as the
/// server's `times_key` strips them. None when the line is not a list item.
pub fn prefix_len(raw: &str) -> Option<usize> {
    let s = raw.trim_start();
    let mark = if s.starts_with(['-', '*', '+']) {
        1
    } else {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        (n > 0 && s[n..].starts_with(['.', ')'])).then_some(n + 1)?
    };
    let after = &s[mark..];
    let gap = after.len() - after.trim_start().len();
    if gap == 0 {
        return None;
    }
    let mut at = raw.len() - s.len() + mark + gap;
    let rest = &raw[at..];
    if rest
        .get(..3)
        .is_some_and(|b| matches!(b, "[ ]" | "[x]" | "[X]"))
    {
        at += 3 + (rest[3..].len() - rest[3..].trim_start().len());
    }
    Some(at)
}

/// `YYYY-MM-DD` and an optional ` H:MM`/` HH:MM` at the start of `s`: its length.
fn date_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let digits = |r: Range<usize>| r.clone().all(|i| b.get(i).is_some_and(u8::is_ascii_digit));
    let dashes = b.get(4) == Some(&b'-') && b.get(7) == Some(&b'-');
    if !(digits(0..4) && dashes && digits(5..7) && digits(8..10)) {
        return None;
    }
    for h in [2, 1] {
        let colon = b.get(11 + h) == Some(&b':');
        if b.get(10) == Some(&b' ') && digits(11..11 + h) && colon && digits(12 + h..14 + h) {
            return Some(14 + h);
        }
    }
    Some(10)
}

/// Where `body`'s dates (`➕✅📅⏳🛫⏰ date`) and repeat mark (`🔁 every …`, up to the next
/// `⏰➕✅`) are, each with the spaces before it: the server's `KEY_MARKS` and `REPEAT_MARK`.
pub fn marks(body: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut i = 0;
    while let Some(c) = body[i..].chars().next() {
        let next = i + c.len_utf8();
        let rest = &body[next..];
        let end = match c {
            '➕' | '✅' | '📅' | '⏳' | '🛫' | '⏰' => rest
                .strip_prefix(' ')
                .and_then(date_len)
                .map(|n| next + 1 + n),
            '🔁' if rest.starts_with(" every ") => Some(
                rest.find(['⏰', '➕', '✅'])
                    .map_or(body.len(), |e| next + e),
            ),
            _ => None,
        };
        match end {
            Some(end) => {
                let start = body[..i]
                    .trim_end()
                    .len()
                    .max(out.last().map_or(0, |r| r.end));
                out.push(start..end);
                i = end;
            }
            None => i = next,
        }
    }
    out
}

/// How deep a line sits, as the phone's `Md.depth`: a level per tab or four spaces.
pub fn depth(raw: &str) -> usize {
    let ws = &raw[..raw.len() - raw.trim_start_matches([' ', '\t']).len()];
    ws.matches('\t').count() + ws.matches(' ').count() / 4
}

/// The first `✅ YYYY-MM-DD` in the line, when it is a date.
pub fn done_date(raw: &str) -> Option<&str> {
    raw.match_indices("✅ ")
        .find_map(|(i, m)| raw[i + m.len()..].get(..10).filter(|d| real_date(d)))
}

/// `YYYY-MM-DD` naming a day that exists.
pub fn real_date(d: &str) -> bool {
    date_len(d) == Some(10) && chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
}

/// `raw` ticked or unticked as valkrie's `md::set_done`: its first box made `[x]` or `[ ]`,
/// and every `✅ YYYY-MM-DD` dropped with the spaces before it.
pub fn set_done(raw: &str, done: bool) -> String {
    let first = ["[ ]", "[x]", "[X]"]
        .iter()
        .filter_map(|b| raw.find(b))
        .min();
    let boxed = match first {
        Some(i) => format!(
            "{}{}{}",
            &raw[..i],
            if done { "[x]" } else { "[ ]" },
            &raw[i + 3..]
        ),
        None => raw.into(),
    };
    let mut out = String::new();
    let mut at = 0;
    for (i, m) in boxed.match_indices("✅ ") {
        let end = i + m.len() + 10;
        if i >= at && boxed.get(i + m.len()..end).and_then(date_len).is_some() {
            out.push_str(&boxed[at..boxed[..i].trim_end().len().max(at)]);
            at = end;
        }
    }
    out.push_str(&boxed[at..]);
    out
}

/// A line's words: no mark, box, dates or repeat, spaces collapsed (valkrie `md::times_key`,
/// the key Home.times files a line under).
pub fn key(raw: &str) -> String {
    let body = &raw[prefix_len(raw).unwrap_or(0)..];
    let mut s = String::new();
    let mut at = 0;
    for r in marks(body) {
        s.push_str(&body[at..r.start]);
        s.push(' ');
        at = r.end;
    }
    s.push_str(&body[at..]);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `raw` with its words made `words`: its mark, box, dates, repeat and trailing spaces kept, as
/// editing the words in place on the phone keeps them. None for a line that is no list item.
pub fn reword(raw: &str, words: &str) -> Option<String> {
    let p = prefix_len(raw)?;
    let body = &raw[p..];
    let end = body.trim_end().len();
    let kept: String = marks(body)
        .into_iter()
        .map(|r| &body[r.start..r.end.min(end)])
        .collect();
    Some(format!(
        "{}{}{kept}{}",
        &raw[..p],
        words.trim(),
        &body[end..]
    ))
}
