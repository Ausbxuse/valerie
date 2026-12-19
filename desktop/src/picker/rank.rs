//! The rows a query keeps, best first: fzf's extended syntax and scoring (smart case, `'exact`,
//! `^start`, `end$`, `!not`, space-separated terms) through Helix's matcher (nucleo), files with
//! its path bonuses; a first `>` `@` `#` `/` keeps one kind (`*`: rg's rows, as rg found them). With no query, the rows' own order.

use std::cmp::Reverse;
use std::sync::LazyLock;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use rayon::prelude::*;

use super::item::{Item, Kind, scope};

/// Rows kept after ranking (the count still says how many match).
pub const MAX: usize = 2000;

type Hit = (Reverse<u32>, usize, usize);

/// Only a full rescore of a large list uses workers. Limit the fan-out so searches leave
/// cores for drawing and input. A failed pool setup falls back to the same sequential rank.
static WORKERS: LazyLock<Option<rayon::ThreadPool>> = LazyLock::new(|| {
    let count = std::thread::available_parallelism().ok()?.get().min(4);
    if count < 2 {
        return None;
    }
    rayon::ThreadPoolBuilder::new()
        .num_threads(count)
        .thread_name(|i| format!("picker-{i}"))
        .build()
        .ok()
});

/// A shard's rows below MAX cannot be in the global top MAX. Keep original indices as
/// the tie-breaker so thread scheduling never changes which row Enter will open.
pub(super) fn search(query: &str, items: &[Item]) -> Ranked {
    let (kind, rest) = scope(query);
    if items.len() < 12_000 || rest.trim().is_empty() || kind == Some(Kind::Grep) {
        return Query::new(query).rank(items);
    }
    let Some(pool) = WORKERS.as_ref() else {
        return Query::new(query).rank(items);
    };
    let width = items.len().div_ceil(pool.current_num_threads());
    let parts: Vec<_> = pool.install(|| {
        items
            .par_chunks(width)
            .enumerate()
            .map(|(i, rows)| {
                let mut counts = Ranked::default();
                let hits = Query::new(query).score_rows(rows, i * width, MAX, &mut counts);
                (counts, hits)
            })
            .collect()
    });
    let mut ranked = Ranked::default();
    let mut best = Vec::new();
    for (counts, hits) in parts {
        ranked.total += counts.total;
        ranked.matched += counts.matched;
        best.extend(hits);
    }
    ranked.merge(best, MAX);
    ranked
}

/// The ranking: indices into the rows, best first, how many match in all, of how many the
/// query's kind has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ranked {
    pub rows: Vec<usize>,
    // The best matching rows so far, ordered by score, label length and original position.
    best: Vec<Hit>,
    pub matched: usize,
    pub total: usize,
}

/// One query's matcher, for ranking and for the matched characters of the rows on screen.
pub struct Query {
    kind: Option<Kind>,
    pattern: Option<Pattern>,
    /// The words typed, without the kind's prefix.
    words: String,
    plain: Matcher,
    paths: Matcher,
    buf: Vec<char>,
}

impl Query {
    pub fn new(query: &str) -> Query {
        let (kind, rest) = scope(query);
        let pattern = (!rest.trim().is_empty())
            .then(|| Pattern::parse(rest, CaseMatching::Smart, Normalization::Smart));
        Query {
            kind,
            pattern,
            words: rest.to_string(),
            plain: Matcher::new(Config::DEFAULT),
            paths: Matcher::new(Config::DEFAULT.match_paths()),
            buf: Vec::new(),
        }
    }

    /// A query over plain text, with no prefix scoping (the navigator's filter).
    pub fn text(query: &str) -> Query {
        let mut q = Query::new("");
        q.pattern = (!query.trim().is_empty())
            .then(|| Pattern::parse(query, CaseMatching::Smart, Normalization::Smart));
        q
    }

    /// `hay`'s score and matched chars (sorted char indices), `None` when it doesn't match.
    pub fn find(&mut self, hay: &str) -> Option<(u32, Vec<usize>)> {
        let Some(p) = &self.pattern else {
            return Some((0, Vec::new()));
        };
        let mut at = Vec::new();
        let score = p.indices(Utf32Str::new(hay, &mut self.buf), &mut self.plain, &mut at)?;
        at.sort_unstable();
        at.dedup();
        Some((score, at.into_iter().map(|i| i as usize).collect()))
    }

    fn keeps(&self, it: &Item) -> bool {
        self.kind
            .map_or(it.kind.unprefixed(), |k| k.prefix() == it.kind.prefix())
    }

    /// Score an in-scope row, skipping label allocations on the file search path.
    fn score(&mut self, it: &Item) -> Option<u32> {
        let Some(p) = self.pattern.as_ref().filter(|_| it.kind != Kind::Grep) else {
            return Some(0);
        };
        let m = if it.kind == Kind::File {
            &mut self.paths
        } else {
            &mut self.plain
        };
        if it.kind == Kind::Action {
            let name = p.score(Utf32Str::new(&it.label, &mut self.buf), m);
            return name.or_else(|| self.described(it).map(|_| 1));
        }
        if it.kind == Kind::File || it.detail.is_empty() {
            return p.score(Utf32Str::new(&it.label, &mut self.buf), m);
        }
        p.score(Utf32Str::new(&it.hay(), &mut self.buf), m)
    }

    /// The matched characters of an action its name alone doesn't match.
    fn described(&mut self, it: &Item) -> Option<Vec<usize>> {
        let words = self.words.clone();
        super::described::find(&words, &it.label, &it.detail, |term| {
            let p = Pattern::parse(term, CaseMatching::Smart, Normalization::Smart);
            let mut at = Vec::new();
            let name = Utf32Str::new(&it.label, &mut self.buf);
            p.indices(name, &mut self.plain, &mut at)?;
            Some(at.into_iter().map(|i| i as usize).collect())
        })
    }

    /// The matched characters (char indices into `it.hay()`), sorted.
    pub fn hits(&mut self, it: &Item) -> Vec<usize> {
        let (Some(p), true) = (&self.pattern, self.keeps(it) && it.kind != Kind::Grep) else {
            return Vec::new();
        };
        let m = if it.kind == Kind::File {
            &mut self.paths
        } else {
            &mut self.plain
        };
        let mut at = Vec::new();
        let action = it.kind == Kind::Action;
        let hay = if action { it.label.clone() } else { it.hay() };
        let found = p.indices(Utf32Str::new(&hay, &mut self.buf), m, &mut at);
        if action && found.is_none() {
            return self.described(it).unwrap_or_default();
        }
        at.sort_unstable();
        at.dedup();
        at.into_iter().map(|i| i as usize).collect()
    }

    /// Every row's rank: score, then the shorter, then the earlier.
    pub fn rank(&mut self, items: &[Item]) -> Ranked {
        self.rank_limit(items, MAX)
    }

    pub(super) fn rank_limit(&mut self, items: &[Item], limit: usize) -> Ranked {
        let mut ranked = Ranked::default();
        self.append(&mut ranked, items, 0, limit);
        ranked
    }

    /// A new batch cannot promote any previous row below the cutoff. Score only the new
    /// arrivals, then merge their best rows with the previous winners.
    pub(super) fn append(
        &mut self,
        ranked: &mut Ranked,
        items: &[Item],
        start: usize,
        limit: usize,
    ) {
        let new = self.score_rows(&items[start..], start, limit, ranked);
        ranked.merge(new, limit);
    }

    fn score_rows(
        &mut self,
        items: &[Item],
        start: usize,
        limit: usize,
        ranked: &mut Ranked,
    ) -> Vec<Hit> {
        let ordered = self.pattern.is_none() || self.kind == Some(Kind::Grep);
        let mut new = Vec::new();
        for (offset, it) in items.iter().enumerate() {
            let i = start + offset;
            if !self.keeps(it) {
                continue;
            }
            ranked.total += 1;
            if ordered {
                ranked.matched += 1;
                if ranked.rows.len() < limit {
                    ranked.rows.push(i);
                }
            } else if let Some(score) = self.score(it) {
                ranked.matched += 1;
                new.push((Reverse(score), it.label.len(), i));
            }
        }
        truncate(&mut new, limit);
        new
    }
}

fn truncate(hits: &mut Vec<Hit>, limit: usize) {
    if hits.len() > limit {
        hits.select_nth_unstable(limit);
        hits.truncate(limit);
    }
}

impl Ranked {
    /// Extending a plain file term can only remove candidates. Re-score the complete set
    /// to preserve order. A truncated set, edits to operators and scope changes start over.
    pub(super) fn refine(&self, items: &[Item], previous: &str, next: &str) -> Option<Self> {
        if self.matched != self.rows.len()
            || !previous.starts_with('/')
            || !next.starts_with(previous)
        {
            return None;
        }
        let plain = next[1..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b));
        if !plain {
            return None;
        }
        let mut query = Query::new(next);
        let mut hits = Vec::with_capacity(self.matched);
        for &i in &self.rows {
            if let Some(score) = query.score(&items[i]) {
                hits.push((Reverse(score), items[i].label.len(), i));
            }
        }
        let mut ranked = Self {
            matched: hits.len(),
            total: self.total,
            ..Self::default()
        };
        ranked.merge(hits, MAX);
        Some(ranked)
    }

    fn merge(&mut self, mut new: Vec<Hit>, limit: usize) {
        if new.is_empty() {
            return;
        }
        truncate(&mut new, limit);
        new.sort_unstable();
        let mut a = self.best.iter().copied().peekable();
        let mut b = new.into_iter().peekable();
        let best: Vec<_> = std::iter::from_fn(|| match (a.peek(), b.peek()) {
            (Some(x), Some(y)) if x <= y => a.next(),
            (_, Some(_)) => b.next(),
            _ => a.next(),
        })
        .take(limit)
        .collect();
        self.rows.clear();
        self.rows.extend(best.iter().map(|&(_, _, i)| i));
        self.best = best;
    }
}

#[cfg(test)]
#[path = "rank_tests.rs"]
mod tests;
