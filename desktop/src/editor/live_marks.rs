//! The marks a note's line opens with: a quote's `>`s, a list item's bullet and box, a heading's `#`s, a callout's kind.

/// The bytes of `line` before its words: indent, `>`s, a bullet or number, a task's box, `#`s.
pub fn lead(line: &str) -> usize {
    let line = line.split('\n').next().unwrap_or("");
    let mut at = 0;
    let blanks = |s: &str| s.len() - s.trim_start_matches([' ', '\t']).len();
    at += blanks(line);
    while line[at..].starts_with('>') {
        at += 1;
        at += blanks(&line[at..]);
    }
    let rest = &line[at..];
    let bullet = rest.starts_with(['-', '*', '+']).then_some(1);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let number = (digits > 0 && rest[digits..].starts_with(['.', ')'])).then_some(digits + 1);
    let hashes = rest.len() - rest.trim_start_matches('#').len();
    let head = (1..=6).contains(&hashes).then_some(hashes);
    let Some(n) = bullet.or(number).or(head) else {
        return at;
    };
    let after = &line[at + n..];
    if !after.is_empty() && blanks(after) == 0 {
        return at;
    }
    at += n + blanks(after);
    let rest = &line.as_bytes()[at..];
    if head.is_none() && rest.len() >= 3 && rest[0] == b'[' && rest[2] == b']' {
        at += 3 + blanks(&line[at + 3..]);
    }
    at
}

/// The lines of the note's front matter, its two `---` with it; 0 when it has none.
pub fn front_matter(lines: &[String]) -> usize {
    if lines.first().is_none_or(|l| l.trim_end() != "---") {
        return 0;
    }
    let end = lines.iter().skip(1).position(|l| l.trim_end() == "---");
    end.map_or(0, |i| i + 2)
}

/// Where a callout's line (`> [!note] Title`, Obsidian's) ends its kind.
pub fn callout_title(line: &str) -> Option<usize> {
    let body = line.trim_start().strip_prefix('>')?.trim_start();
    let kind = body.strip_prefix("[!")?;
    let end = kind.find(']')?;
    let known = ["note", "tip", "important", "warning", "caution"];
    let known = known.iter().any(|k| kind[..end].eq_ignore_ascii_case(k));
    known.then(|| line.len() - body.len() + 2 + end + 1)
}

#[cfg(test)]
mod tests {
    use super::{callout_title, lead};

    #[test]
    fn a_line_s_leading_marks() {
        let cases = [
            ("plain", 0),
            ("## Head", 3),
            ("- [ ] tea", 6),
            ("  - milk", 4),
            ("12. x", 4),
            ("> > q", 4),
            ("> - [x] q", 8),
            ("#tag", 0),
            ("-5 degrees", 0),
            ("**bold**", 0),
            ("- ", 2),
        ];
        for (line, want) in cases {
            assert_eq!(lead(line), want, "{line}");
        }
    }

    #[test]
    fn a_callout_s_kind_ends_before_its_title() {
        assert_eq!(callout_title("> [!note] Soil"), Some(9));
        assert_eq!(callout_title("> [!WARNING]"), Some(12));
        assert_eq!(callout_title("> [!what] x"), None);
        assert_eq!(callout_title("[!note]"), None);
    }
}
