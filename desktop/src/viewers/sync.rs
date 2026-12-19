//! Paper mode's typst / LaTeX sync by text: the source's prose words against the PDF's
//! words (n-gram votes), both ways.

use super::prose::SrcTok;
use super::words::PageWords;
use std::collections::{HashMap, HashSet};

fn fold_char(c: char, out: &mut String) {
    match c {
        'ﬁ' => out.push_str("fi"),
        'ﬂ' => out.push_str("fl"),
        'ﬀ' => out.push_str("ff"),
        'ﬃ' => out.push_str("ffi"),
        'ﬄ' => out.push_str("ffl"),
        c => out.extend(c.to_lowercase()),
    }
}

/// Lower-case alphanumeric runs of a piece of text.
pub fn norm_tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() || matches!(c, 'ﬁ' | 'ﬂ' | 'ﬀ' | 'ﬃ' | 'ﬄ') {
            fold_char(c, &mut cur);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// One word of the PDF's text stream: its token and which page / word it is.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfTok {
    pub text: String,
    pub page: usize,
    pub word: usize,
}

/// The PDF's words as one token stream; a word hyphenated at a line's end is
/// joined with the next line's first ("spring-" "constant" stays two, "consid-"
/// "ered" becomes "considered").
pub fn pdf_tokens(pages: &[PageWords]) -> Vec<PdfTok> {
    let mut out: Vec<PdfTok> = Vec::new();
    let mut join = false;
    for (pi, p) in pages.iter().enumerate() {
        let ends: HashSet<usize> = p
            .lines
            .iter()
            .filter(|l| !l.words.is_empty())
            .map(|l| l.words.end - 1)
            .collect();
        for (wi, w) in p.words.iter().enumerate() {
            let toks = norm_tokens(&w.text);
            for (k, t) in toks.iter().enumerate() {
                if k == 0
                    && join
                    && let Some(last) = out.last_mut()
                {
                    last.text.push_str(t);
                    continue;
                }
                out.push(PdfTok {
                    text: t.clone(),
                    page: pi,
                    word: wi,
                });
            }
            join = ends.contains(&wi)
                && w.text.ends_with('-')
                && w.text.chars().rev().nth(1).is_some_and(char::is_alphabetic);
        }
    }
    out
}

/// Where `needle` sits in `hay`: the offset (hay index of needle[0], may be
/// negative) with the most n-gram votes, and those votes. Trigrams weigh 3,
/// bigrams 2, words 1 (only words that occur at most twice in `hay`). Ties go to
/// the offset nearest `near`.
pub fn align(hay: &[&str], needle: &[&str], near: Option<i64>) -> Option<(i64, u32)> {
    if hay.is_empty() || needle.is_empty() {
        return None;
    }
    let mut votes: HashMap<i64, u32> = HashMap::new();
    let mut count: HashMap<&str, u32> = HashMap::new();
    for t in hay {
        *count.entry(t).or_default() += 1;
    }
    for n in 1..=3usize {
        if needle.len() < n {
            break;
        }
        let mut index: HashMap<&[&str], Vec<usize>> = HashMap::new();
        for (j, g) in hay.windows(n).enumerate() {
            index.entry(g).or_default().push(j);
        }
        for (i, g) in needle.windows(n).enumerate() {
            if n == 1 && (count.get(g[0]).copied().unwrap_or(0) > 2 || g[0].len() < 3) {
                continue;
            }
            if let Some(js) = index.get(g) {
                // a very common n-gram says little
                if js.len() > 50 {
                    continue;
                }
                for &j in js {
                    *votes.entry(j as i64 - i as i64).or_default() += n as u32;
                }
            }
        }
    }
    let near = near.unwrap_or(0);
    votes
        .into_iter()
        .max_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| (b.0 - near).abs().cmp(&(a.0 - near).abs()))
        })
        .filter(|v| v.1 >= 2)
}

/// Forward search: the PDF token range for source line `line` (0-based) with the
/// cursor at byte `col`: (first, last, the cursor's token), indices into `pdf`.
/// A line with no prose of its own (`#lorem(80)`, a heading's markup) is placed
/// by the nearest lines around it.
pub fn forward(
    pdf: &[PdfTok],
    src: &[SrcTok],
    line: usize,
    col: usize,
    near: Option<usize>,
) -> Option<(usize, usize, usize)> {
    let hay: Vec<&str> = pdf.iter().map(|t| t.text.as_str()).collect();
    let near = near.map(|n| n as i64);
    let on = |l: usize| -> Vec<usize> {
        src.iter()
            .enumerate()
            .filter(|(_, t)| t.line == l)
            .map(|(i, _)| i)
            .collect()
    };
    let mine = on(line);
    if !mine.is_empty() {
        let needle: Vec<&str> = mine.iter().map(|&i| src[i].text.as_str()).collect();
        if let Some((off, _)) = align(&hay, &needle, near) {
            let k = mine.iter().rposition(|&i| src[i].col <= col).unwrap_or(0);
            let clamp = |v: i64| v.clamp(0, pdf.len() as i64 - 1) as usize;
            // each source word where it landed: the PDF has words the source does
            // not (a reference's "Equation 2"), so the offset drifts by a few
            let land = |i: usize| -> Option<usize> {
                (0..=4i64)
                    .flat_map(|d| [d, -d])
                    .map(|d| off + i as i64 + d)
                    .find(|&j| j >= 0 && (j as usize) < hay.len() && hay[j as usize] == needle[i])
                    .map(|j| j as usize)
            };
            let landed: Vec<usize> = (0..needle.len()).filter_map(land).collect();
            let (a, b) = match (landed.iter().min(), landed.iter().max()) {
                (Some(&a), Some(&b)) if b - a <= needle.len() + 8 => (a, b),
                _ => (clamp(off), clamp(off + needle.len() as i64 - 1)),
            };
            let at = land(k).unwrap_or_else(|| clamp(off + k as i64));
            return Some((a, b, at));
        }
    }
    // context: up to 6 source tokens either side of the line, nearest first
    let first = src.iter().position(|t| t.line >= line).unwrap_or(src.len());
    let before: Vec<usize> = (first.saturating_sub(12)..first).collect();
    let after: Vec<usize> =
        (first + mine.len()..(first + mine.len() + 12).min(src.len())).collect();
    for (ctx, is_before) in [(before, true), (after, false)] {
        if ctx.is_empty() {
            continue;
        }
        let needle: Vec<&str> = ctx.iter().map(|&i| src[i].text.as_str()).collect();
        if let Some((off, _)) = align(&hay, &needle, near) {
            let at = if is_before {
                off + needle.len() as i64
            } else {
                off - 1
            };
            let at = at.clamp(0, pdf.len() as i64 - 1) as usize;
            return Some((at, at, at));
        }
    }
    None
}

/// Inverse search: the source place (0-based line, byte col) of PDF token `at`,
/// from the PDF words around it, and whether it is exact. Text the source does
/// not spell out (`#lorem(80)`, a bibliography) lands, not exact, on the nearest
/// prose before (else after) it.
pub fn inverse(pdf: &[PdfTok], src: &[SrcTok], at: usize) -> Option<(usize, usize, bool)> {
    if pdf.is_empty() || src.is_empty() {
        return None;
    }
    let at = at.min(pdf.len() - 1);
    let hay: Vec<&str> = src.iter().map(|t| t.text.as_str()).collect();
    // the source index of PDF token `k` by the window a..b; `snap`: the nearest
    // window token that really matches there (back: at or before k, else after)
    let place_snap = |a: usize, b: usize, k: usize, snap: Option<bool>| -> Option<usize> {
        let needle: Vec<&str> = pdf[a..b].iter().map(|t| t.text.as_str()).collect();
        let (off, _) = align(&hay, &needle, None)?;
        let at_src = |j: usize| off + (j - a) as i64;
        let hit = |j: usize| {
            let i = at_src(j);
            i >= 0 && (i as usize) < hay.len() && hay[i as usize] == needle[j - a]
        };
        let j = match snap {
            None => k,
            Some(true) => (a..=k).rev().find(|&j| hit(j))?,
            Some(false) => (k..b).find(|&j| hit(j))?,
        };
        Some(at_src(j).clamp(0, src.len() as i64 - 1) as usize)
    };
    let place = |a: usize, b: usize, k: usize| place_snap(a, b, k, None);
    // widen the window until it lands
    for span in [6usize, 12, 24] {
        let (a, b) = (at.saturating_sub(span), (at + span + 1).min(pdf.len()));
        if let Some(i) = place(a, b, at) {
            return Some((src[i].line, src[i].col, true));
        }
    }
    // the nearest prose that does land: back first, then on
    for d in (12..600).step_by(6) {
        if d <= at {
            let e = at - d;
            if let Some(i) = place_snap(e.saturating_sub(12), e + 1, e, Some(true)) {
                return Some((src[i].line, src[i].col, false));
            }
        }
        let e = at + d;
        if e < pdf.len()
            && let Some(i) = place_snap(e, (e + 13).min(pdf.len()), e, Some(false))
        {
            return Some((src[i].line, src[i].col, false));
        }
    }
    None
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
