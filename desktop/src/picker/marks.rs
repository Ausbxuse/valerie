//! Tab toggles a place, Shift-Tab steps back and Ctrl-Q sends marked places or all matches to nvim.
use super::item::{Go, Item};
use super::rank::Query;
use super::state::{Out, Picker};

impl Picker {
    /// Use stable destinations, since streamed groups may be replaced or moved as a unit.
    pub fn marked(&self, item: &Item) -> bool {
        !self.marks.is_empty()
            && item
                .go
                .place()
                .is_some_and(|place| self.marks.contains_key(&place))
    }

    fn toggle(&mut self, index: usize) {
        let item = &self.items[index];
        if let Some(place) = item.go.place()
            && self.marks.remove(&place).is_none()
        {
            self.marks.insert(place, item.clone());
        }
    }

    pub fn mark(&mut self, direction: isize) {
        if let Some(&i) = self.ranked.rows.get(self.sel) {
            self.toggle(i);
            self.move_sel(direction);
        }
    }

    pub fn toggle_all(&mut self) {
        for index in self.all_matches() {
            self.toggle(index);
        }
    }

    fn all_matches(&self) -> Vec<usize> {
        if self.ranked.matched == self.ranked.rows.len() {
            return self.ranked.rows.clone();
        }
        Query::new(&self.query)
            .rank_limit(&self.items, usize::MAX)
            .rows
    }

    pub fn accept(&self, all: bool) -> Out {
        if !all && self.marks.len() == 1 {
            return Out::Pick(self.marks.values().next().unwrap().clone());
        }
        if !self.marks.is_empty() {
            return Out::Quickfix(self.marks.values().cloned().collect());
        }
        if all {
            let rows: Vec<_> = self
                .all_matches()
                .into_iter()
                .map(|i| &self.items[i])
                .filter(|it| it.go.place().is_some())
                .cloned()
                .collect();
            if !rows.is_empty() {
                return Out::Quickfix(rows);
            }
        }
        self.selected().cloned().map_or(Out::Stay, Out::Pick)
    }
}

pub type Place = (Option<std::path::PathBuf>, u32, u32);

impl Go {
    pub fn place(&self) -> Option<Place> {
        match self {
            Self::File(path) => Some((Some(path.clone()), 1, 1)),
            Self::Line(path, line) => Some((Some(path.clone()), *line, 1)),
            Self::BufLine(line, col) => Some((None, *line, *col)),
            _ => None,
        }
    }
}
