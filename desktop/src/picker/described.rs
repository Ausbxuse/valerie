//! A query against an action's row, as iter-864's palette: fuzzy only within the name, what it
//! does only by a piece of its text, so "theme" never finds "the input method". A row found by
//! its name is above one found by its description.

/// The matched chars (indices into `name  about`) of a query that the name alone didn't match:
/// each term a piece of the description, or `in_name`'s chars for it.
pub fn find(
    query: &str,
    name: &str,
    about: &str,
    mut in_name: impl FnMut(&str) -> Option<Vec<usize>>,
) -> Option<Vec<usize>> {
    let lower = |s: &str| -> Vec<char> { s.chars().flat_map(char::to_lowercase).collect() };
    let (names, abouts) = (lower(name), lower(about));
    let start = name.chars().count() + 2;
    let mut at = Vec::new();
    for term in query.split_whitespace() {
        if let Some(not) = term.strip_prefix('!') {
            let not = lower(not);
            if place(&names, &not).or(place(&abouts, &not)).is_some() {
                return None;
            }
            continue;
        }
        if let Some(hits) = in_name(term) {
            at.extend(hits);
            continue;
        }
        let term = lower(term.trim_start_matches(['\'', '^']).trim_end_matches('$'));
        let i = place(&abouts, &term)?;
        at.extend((i..i + term.len()).map(|c| start + c));
    }
    at.sort_unstable();
    at.dedup();
    Some(at)
}

/// Where `piece` is in `text`, a word's start first.
fn place(text: &[char], piece: &[char]) -> Option<usize> {
    if piece.is_empty() {
        return None;
    }
    let found = |i: &usize| text[*i..].starts_with(piece);
    let starts = |i: &usize| *i == 0 || !text[i - 1].is_alphanumeric();
    let all = || (0..text.len()).filter(found);
    all().find(starts).or_else(|| all().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(query: &str) -> Option<Vec<usize>> {
        let name = |t: &str| (t == "emoji").then(|| vec![0]);
        find(query, "Emoji", "the input method", name)
    }

    #[test]
    fn a_description_matches_by_a_piece_only() {
        assert_eq!(hit("input"), Some((11..16).collect()));
        assert_eq!(hit("theme"), None, "t-h-e … m-e is no match");
        assert_eq!(hit("emoji the"), Some(vec![0, 7, 8, 9]));
        assert_eq!(hit("input !method"), None);
    }
}
