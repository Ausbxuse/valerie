//! A paper's references and their targets, without I/O, as iter-864's smart jump read them from
//! the text: "Figure 3" / "Fig. 3" / "Table 2" / "[12]" / "Eq. (4)" or a bare "(4)" /
//! "Section 2.1" / "§2", resolved to the caption line, the bibliography line starting "[12]",
//! the "(4)" alone at its line's end, or the heading line "2.1 Method".

use std::collections::HashMap;

use super::words::{PageWords, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefKind {
    Figure,
    Table,
    Cite,
    Equation,
    Section,
}

impl RefKind {
    pub fn name(self) -> &'static str {
        match self {
            RefKind::Figure => "Figure",
            RefKind::Table => "Table",
            RefKind::Cite => "Reference",
            RefKind::Equation => "Equation",
            RefKind::Section => "Section",
        }
    }
}

/// A reference in the text: where it is (page, points) and what it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub page: usize,
    pub rect: [f32; 4],
    pub kind: RefKind,
    pub num: String,
}

/// Where a reference points: its target line (page, points).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub page: usize,
    pub rect: [f32; 4],
}

/// The number in a word: "3", "3.", "3:", "(4)", "4),", "2.1", "3a" → "3", "3", "3", "4", "4",
/// "2.1", "3a".
pub fn num_of(w: &str) -> Option<String> {
    let w = w.trim_start_matches(['(', '[', '§']);
    let mut out = String::new();
    let mut chars = w.chars().peekable();
    while let Some(&c) = chars.peek() {
        let mut look = chars.clone();
        look.next();
        let dot_digit =
            c == '.' && !out.is_empty() && look.peek().is_some_and(char::is_ascii_digit);
        if !c.is_ascii_digit() && !dot_digit {
            break;
        }
        out.push(c);
        chars.next();
    }
    if out.is_empty() {
        return None;
    }
    // one letter of a sub-figure ("3a"), then only punctuation
    if let Some(&c) = chars.peek().filter(|c| c.is_ascii_lowercase()) {
        let mut look = chars.clone();
        look.next();
        if look.peek().is_none_or(|d| !d.is_alphanumeric()) {
            out.push(c);
            chars.next();
        }
    }
    let rest_punct = chars.all(|c| matches!(c, '.' | ',' | ':' | ';' | ')' | ']'));
    rest_punct.then_some(out)
}

fn kind_word(w: &str) -> Option<RefKind> {
    Some(match w {
        "Figure" | "Figures" | "Fig." | "Figs." | "figure" | "fig." => RefKind::Figure,
        "Table" | "Tables" | "Tab." | "table" => RefKind::Table,
        "Eq." | "Eqs." | "Eqn." | "Equation" | "Equations" | "eq." | "equation" => {
            RefKind::Equation
        }
        "Section" | "Sections" | "Sec." | "Secs." | "section" | "§" => RefKind::Section,
        _ => return None,
    })
}

/// "[3]", "[3, 5]", "[3–5]" starting at word `i`: each number's word, and the bracket's last
/// word.
fn cites(ws: &[Word], i: usize) -> Option<(Vec<(usize, String)>, usize)> {
    let mut nums = Vec::new();
    for (j, w) in ws.iter().enumerate().skip(i).take(8) {
        for part in w.text.split([',', ';', '–', '-', ' ']) {
            let part = part.trim_matches(|c: char| matches!(c, '[' | ']' | '.' | ':'));
            if part.is_empty() {
                continue;
            }
            if !part.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            nums.push((j, part.to_string()));
        }
        if w.text.contains(']') {
            return (!nums.is_empty()).then_some((nums, j));
        }
    }
    None
}

/// Every reference on page `page`, in reading order.
pub fn find_refs(p: &PageWords, page: usize) -> Vec<Ref> {
    let mut out = Vec::new();
    let ws = &p.words;
    let at = |i: usize, kind, num| Ref {
        page,
        rect: ws[i].r,
        kind,
        num,
    };
    let mut i = 0;
    while i < ws.len() {
        let t = ws[i].text.as_str();
        if let Some(kind) = kind_word(t) {
            // "Figure 3", "Figures 3 and 4" (the first), "Eq. (4)"
            if let Some(n) = ws.get(i + 1).and_then(|w| num_of(&w.text)) {
                out.push(at(i + 1, kind, n));
                i += 1;
            }
        } else if let Some(n) = t.strip_prefix('§').and_then(num_of) {
            out.push(at(i, RefKind::Section, n));
        } else if t.starts_with('[')
            && let Some((nums, last)) = cites(ws, i)
        {
            out.extend(nums.into_iter().map(|(j, n)| at(j, RefKind::Cite, n)));
            i = last;
        } else if t.starts_with('(')
            && let Some(n) = num_of(t).filter(|n| !n.contains('.'))
            && t.trim_end_matches(['.', ',', ';', ':']).ends_with(')')
        {
            // a bare "(4)": an equation, if one has that number
            out.push(at(i, RefKind::Equation, n));
        }
        i += 1;
    }
    out
}

fn line_words(p: &PageWords, li: usize) -> &[Word] {
    p.lines.get(li).map_or(&[], |l| &p.words[l.words.clone()])
}

/// The body text's line height on a page (the median), for telling headings.
fn median_line_h(p: &PageWords) -> f32 {
    let mut hs: Vec<f32> = p.lines.iter().map(|l| l.r[3] - l.r[1]).collect();
    hs.retain(|h| *h > 0.0);
    hs.sort_by(f32::total_cmp);
    hs.get(hs.len() / 2).copied().unwrap_or(0.0)
}

fn all_lines(pages: &[PageWords]) -> impl DoubleEndedIterator<Item = (usize, usize)> + '_ {
    let page_lines = |(pi, p): (usize, &PageWords)| (0..p.lines.len()).map(move |li| (pi, li));
    pages.iter().enumerate().flat_map(page_lines)
}

/// The places `kind num` may point at, best first.
pub fn candidates(pages: &[PageWords], kind: RefKind, num: &str) -> Vec<Target> {
    let at = |(pi, li): (usize, usize)| Target {
        page: pi,
        rect: pages[pi].lines[li].r,
    };
    match kind {
        RefKind::Figure | RefKind::Table => {
            // the caption: a line starting "Figure 3:" (else "Fig. 3." / "Figure 3")
            let mut tiers: [Vec<Target>; 3] = Default::default();
            for (pi, li) in all_lines(pages) {
                let ws = line_words(&pages[pi], li);
                let (Some(a), Some(b)) = (ws.first(), ws.get(1)) else {
                    continue;
                };
                if kind_word(&a.text) != Some(kind) || num_of(&b.text).as_deref() != Some(num) {
                    continue;
                }
                let tier = match b.text.chars().last() {
                    Some(':' | '|') => 0,
                    Some('.') => 1,
                    _ => 2,
                };
                tiers[tier].push(at((pi, li)));
            }
            tiers.into_iter().flatten().collect()
        }
        RefKind::Cite => {
            // the bibliography entry: the last line that starts "[12]"
            let want = format!("[{num}]");
            let starts = |&(pi, li): &(usize, usize)| {
                line_words(&pages[pi], li)
                    .first()
                    .is_some_and(|w| w.text == want)
            };
            all_lines(pages).rfind(starts).map(at).into_iter().collect()
        }
        RefKind::Equation => equation(pages, num).into_iter().collect(),
        RefKind::Section => section(pages, num).map(at).into_iter().collect(),
    }
}

/// "(4)" alone at the end of its line: the only word, or far from the one before.
fn equation(pages: &[PageWords], num: &str) -> Option<Target> {
    let want = format!("({num})");
    all_lines(pages).find_map(|(pi, li)| {
        let ws = line_words(&pages[pi], li);
        let last = ws.last().filter(|w| w.text == want)?;
        let h = (last.r[3] - last.r[1]).max(1.0);
        let alone = ws.len() == 1 || last.r[0] - ws[ws.len() - 2].r[2] > 2.5 * h;
        alone.then_some(Target {
            page: pi,
            rect: last.r,
        })
    })
}

/// A short line starting "2.1" / "2.1." then a capitalised word, the tallest such line
/// (headings are set larger than numbered lists).
fn section(pages: &[PageWords], num: &str) -> Option<(usize, usize)> {
    let mut best: Option<(f32, (usize, usize))> = None;
    for (pi, li) in all_lines(pages) {
        let p = &pages[pi];
        let ws = line_words(p, li);
        if ws.len() < 2 || ws.len() > 12 || ws[0].text.trim_end_matches('.') != num {
            continue;
        }
        if !ws[1].text.chars().next().is_some_and(char::is_uppercase) {
            continue;
        }
        let score = (p.lines[li].r[3] - p.lines[li].r[1]) / median_line_h(p).max(1.0);
        if best.is_none_or(|(s, _)| score > s + 0.01) {
            best = Some((score, (pi, li)));
        }
    }
    best.map(|(_, at)| at)
}

/// A label on a reference that resolves.
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub label: String,
    pub at: Ref,
    pub target: Target,
}

fn same_line(a: [f32; 4], b: [f32; 4]) -> bool {
    a[1] < b[3] && b[1] < a[3]
}

/// Labels for the references on `on_screen` pages that `visible(page, rect)` accepts: only the
/// ones that resolve, and never to themselves (a caption's own "Figure 3:").
pub fn hints(
    pages: &[PageWords],
    on_screen: std::ops::Range<usize>,
    visible: impl Fn(usize, [f32; 4]) -> bool,
) -> Vec<Hint> {
    let mut cache: HashMap<(RefKind, String), Vec<Target>> = HashMap::new();
    let mut refs = Vec::new();
    for pi in on_screen {
        let Some(p) = pages.get(pi) else { continue };
        for r in find_refs(p, pi).into_iter().filter(|r| visible(pi, r.rect)) {
            let key = (r.kind, r.num.clone());
            let ts = cache
                .entry(key)
                .or_insert_with(|| candidates(pages, r.kind, &r.num));
            let other = |t: &&Target| !(t.page == r.page && same_line(t.rect, r.rect));
            if let Some(&t) = ts.iter().find(other) {
                refs.push((r, t));
            }
        }
    }
    let labels = crate::term::hints::labels(refs.len());
    let hint = |((at, target), label)| Hint { label, at, target };
    refs.into_iter().zip(labels).map(hint).collect()
}

#[cfg(test)]
#[path = "refs_tests.rs"]
mod tests;
