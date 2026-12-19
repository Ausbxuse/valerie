//! A window's views (iter-864 layout/views): how many consecutive columns show at once (1 to 4)
//! and the arrangement of their slots per count; none asked for leaves the free strip.

/// The most columns on screen at once.
pub const MAX: u8 = 4;

/// No slot is narrower than this (px): a narrow window shows fewer than asked.
pub const SLOT_MIN: f32 = 270.0;

/// One arrangement: its name and its slots as fractions `[x0, y0, x1, y1]` of the stage, in
/// reading order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrangement {
    pub name: &'static str,
    pub rects: &'static [[f32; 4]],
}

const T: f32 = 1.0 / 3.0;
const U: f32 = 2.0 / 3.0;

const fn a(name: &'static str, rects: &'static [[f32; 4]]) -> Arrangement {
    Arrangement { name, rects }
}

const A1: &[Arrangement] = &[a("Full", &[[0.0, 0.0, 1.0, 1.0]])];
const A2: &[Arrangement] = &[
    a(
        "Side by side",
        &[[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 1.0, 1.0]],
    ),
    a("Stacked", &[[0.0, 0.0, 1.0, 0.5], [0.0, 0.5, 1.0, 1.0]]),
];
const A3: &[Arrangement] = &[
    a(
        "Three columns",
        &[[0.0, 0.0, T, 1.0], [T, 0.0, U, 1.0], [U, 0.0, 1.0, 1.0]],
    ),
    a(
        "Big left, two right",
        &[
            [0.0, 0.0, 0.5, 1.0],
            [0.5, 0.0, 1.0, 0.5],
            [0.5, 0.5, 1.0, 1.0],
        ],
    ),
    a(
        "Two top, one below",
        &[
            [0.0, 0.0, 0.5, 0.5],
            [0.5, 0.0, 1.0, 0.5],
            [0.0, 0.5, 1.0, 1.0],
        ],
    ),
];
const A4: &[Arrangement] = &[
    a(
        "Grid 2x2",
        &[
            [0.0, 0.0, 0.5, 0.5],
            [0.5, 0.0, 1.0, 0.5],
            [0.0, 0.5, 0.5, 1.0],
            [0.5, 0.5, 1.0, 1.0],
        ],
    ),
    a(
        "Four columns",
        &[
            [0.0, 0.0, 0.25, 1.0],
            [0.25, 0.0, 0.5, 1.0],
            [0.5, 0.0, 0.75, 1.0],
            [0.75, 0.0, 1.0, 1.0],
        ],
    ),
    a(
        "Big left, three right",
        &[
            [0.0, 0.0, 0.5, 1.0],
            [0.5, 0.0, 1.0, T],
            [0.5, T, 1.0, U],
            [0.5, U, 1.0, 1.0],
        ],
    ),
    a(
        "Sides + split middle",
        &[
            [0.0, 0.0, 0.25, 1.0],
            [0.25, 0.0, 0.75, 0.5],
            [0.25, 0.5, 0.75, 1.0],
            [0.75, 0.0, 1.0, 1.0],
        ],
    ),
];

/// The arrangements of `n` views; the first is the default.
pub fn arrangements(n: u8) -> &'static [Arrangement] {
    match n {
        0 | 1 => A1,
        2 => A2,
        3 => A3,
        _ => A4,
    }
}

/// A view-changing key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// `Alt-]` (+1) / `Alt-[` (-1).
    Step(i8),
    /// `Alt-\`.
    Next,
    /// `Ctrl-Alt-1..4`.
    Set(u8),
}

/// A window's views. `n` None: the free strip (each column at its own share).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Views {
    pub n: Option<u8>,
    /// The arrangement chosen for each count (index 0 = 1 view).
    pub arr: [u8; 4],
    /// The free strip's columns fully on screen, as last placed (where `Alt-]` steps from).
    pub shown: u8,
    /// The first column of the slots' run, as last placed.
    pub first: usize,
}

impl Views {
    /// The asked-for count, or what the free strip shows.
    pub fn count(&self) -> u8 {
        self.n.unwrap_or(self.shown).clamp(1, MAX)
    }

    pub fn apply(&mut self, op: Op) {
        let n = match op {
            Op::Step(d) => (self.count() as i8 + d).clamp(1, MAX as i8) as u8,
            Op::Set(n) => n.clamp(1, MAX),
            Op::Next => {
                let n = self.count();
                let k = arrangements(n).len();
                self.arr[n as usize - 1] = ((self.arrangement(n) + 1) % k) as u8;
                n
            }
        };
        self.n = Some(n);
    }

    /// The arrangement in use for `n` views (always valid).
    pub fn arrangement(&self, n: u8) -> usize {
        let n = n.clamp(1, MAX);
        self.arr[n as usize - 1] as usize % arrangements(n).len()
    }

    /// How many views a stage `w` px wide holds with `gap` between slots.
    pub fn cap(w: f32, gap: f32) -> u8 {
        (((w + gap) / (SLOT_MIN + gap)).floor() as i64).clamp(1, MAX as i64) as u8
    }

    /// The views that show for `columns` columns in a stage `w` wide (asked for: `n` is Some).
    pub fn effective(&self, columns: usize, w: f32, gap: f32) -> u8 {
        let most = columns.clamp(1, MAX as usize) as u8;
        self.count().min(Self::cap(w, gap)).min(most)
    }

    /// The slots' fractions for `n` views.
    pub fn fractions(&self, n: u8) -> &'static [[f32; 4]] {
        arrangements(n)[self.arrangement(n)].rects
    }
}

/// The first shown of `cols` columns with `k` slots, the focus `f`, `was` before: niri's rule (a
/// focus already in a slot does not scroll; one past an edge scrolls just enough).
pub fn first(cols: usize, k: usize, f: usize, was: usize) -> usize {
    if cols <= k {
        return 0;
    }
    let a = was.min(cols - k);
    if f >= a + k { f + 1 - k } else { a.min(f) }
}

/// One slot edge in px along a `len` px span: inner edges give half the `gap` each side.
pub fn edge(f: f32, len: f32, gap: f32, lo: bool) -> f32 {
    let inner = f > 1e-3 && f < 1.0 - 1e-3;
    let g = if !inner {
        0.0
    } else if lo {
        gap / 2.0
    } else {
        -gap / 2.0
    };
    (f * len + g).round()
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
