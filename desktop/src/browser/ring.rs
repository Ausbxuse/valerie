//! A column's tab list (Firefox's model: one active tab, the others parked), pure and tested.

/// The parked tabs in tab order with the active one's place left out, and that place: the
/// order is `others[..idx]`, the active tab, `others[idx..]`.
#[derive(Debug)]
pub struct Ring<T> {
    others: Vec<T>,
    idx: usize,
}

impl<T> Default for Ring<T> {
    fn default() -> Self {
        Ring {
            others: Vec::new(),
            idx: 0,
        }
    }
}

impl<T> Ring<T> {
    /// The tabs, the active one included.
    pub fn count(&self) -> usize {
        self.others.len() + 1
    }

    /// The active tab's place (0-based).
    pub fn idx(&self) -> usize {
        self.idx
    }

    pub fn parked_mut(&mut self) -> &mut [T] {
        &mut self.others
    }

    /// Every tab in order, the active one at `idx`.
    pub fn ordered<'a>(&'a self, active: &'a T) -> Vec<&'a T> {
        let mut v: Vec<&T> = self.others.iter().collect();
        v.insert(self.idx.min(v.len()), active);
        v
    }

    /// `new` opens right after the active tab; `focus` makes it the active one (true: the
    /// old active tab was parked).
    pub fn open(&mut self, active: &mut T, new: T, focus: bool) -> bool {
        if focus {
            let old = std::mem::replace(active, new);
            self.others.insert(self.idx, old);
            self.idx += 1;
        } else {
            self.others.insert(self.idx, new);
        }
        focus
    }

    /// Makes tab `n` (0-based) the active one; false when it already is or is out of range.
    pub fn goto(&mut self, active: &mut T, n: usize) -> bool {
        if n == self.idx || n >= self.count() {
            return false;
        }
        let j = if n < self.idx { n } else { n - 1 };
        let incoming = self.others.remove(j);
        let at = if n < self.idx { self.idx - 1 } else { self.idx };
        self.others.insert(at, std::mem::replace(active, incoming));
        self.idx = n;
        true
    }

    /// The next (`d` = 1) or previous (-1) tab, wrapping round.
    pub fn step(&mut self, active: &mut T, d: i32) -> bool {
        let n = self.count() as i32;
        self.goto(active, (self.idx as i32 + d).rem_euclid(n) as usize)
    }

    /// Closes the active tab: the one after it takes over (the one before, for the last).
    /// The closed tab; None when it is the only one.
    pub fn close(&mut self, active: &mut T) -> Option<T> {
        if self.others.is_empty() {
            return None;
        }
        if self.idx == self.others.len() {
            self.idx -= 1;
        }
        let incoming = self.others.remove(self.idx);
        Some(std::mem::replace(active, incoming))
    }

    /// Every parked tab, taken out (the column is left with its active one).
    pub fn take_parked(&mut self) -> Vec<T> {
        self.idx = 0;
        std::mem::take(&mut self.others)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(r: &Ring<char>, a: &char) -> String {
        r.ordered(a).into_iter().collect()
    }

    #[test]
    fn open_close_and_the_last_close() {
        let (mut a, mut r) = ('a', Ring::default());
        assert_eq!((r.count(), r.idx()), (1, 0));
        assert!(
            r.open(&mut a, 'b', true),
            "a foreground tab: the old one is parked"
        );
        assert_eq!((a, all(&r, &a), r.idx()), ('b', "ab".into(), 1));
        r.open(&mut a, 'c', false);
        assert_eq!((a, all(&r, &a), r.idx()), ('b', "abc".into(), 1));
        r.open(&mut a, 'd', false);
        assert_eq!(all(&r, &a), "abdc", "right after the active tab");
        assert_eq!(r.close(&mut a), Some('b'));
        assert_eq!(
            (a, all(&r, &a), r.idx()),
            ('d', "adc".into(), 1),
            "the right one takes over"
        );
        r.goto(&mut a, 2);
        assert_eq!(r.close(&mut a), Some('c'));
        assert_eq!(
            (a, all(&r, &a), r.idx()),
            ('d', "ad".into(), 1),
            "the last: the left one"
        );
        assert_eq!(r.close(&mut a), Some('d'));
        assert_eq!(r.close(&mut a), None, "the only tab stays");
        assert_eq!((a, r.count()), ('a', 1));
    }

    #[test]
    fn gt_wraps_and_ngt_goes_to_n() {
        let (mut a, mut r) = ('a', Ring::default());
        for c in ['d', 'c', 'b'] {
            r.open(&mut a, c, false);
        }
        assert_eq!(all(&r, &a), "abcd");
        r.step(&mut a, 1);
        assert_eq!((a, r.idx()), ('b', 1));
        r.goto(&mut a, 3);
        assert_eq!((a, r.idx(), all(&r, &a)), ('d', 3, "abcd".into()));
        r.step(&mut a, 1);
        assert_eq!((a, r.idx()), ('a', 0), "past the last wraps to the first");
        r.step(&mut a, -1);
        assert_eq!((a, r.idx()), ('d', 3), "before the first wraps to the last");
        assert!(!r.goto(&mut a, 3), "the active tab: nothing");
        assert!(!r.goto(&mut a, 9), "out of range");
        r.goto(&mut a, 1);
        assert_eq!((a, all(&r, &a)), ('b', "abcd".into()), "order kept");
        assert_eq!(r.take_parked(), vec!['a', 'c', 'd']);
        assert_eq!((r.count(), r.idx()), (1, 0));
    }
}
