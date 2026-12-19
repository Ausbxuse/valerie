//! A pipe table read into `Block::Table`: each cell's inline spans, the header row, then the rows.

use super::{Align, Block, Walk};

impl Walk {
    pub(super) fn table_start(&mut self, align: Vec<Align>) {
        self.flush();
        let block = Block::Table {
            align,
            head: Vec::new(),
            rows: Vec::new(),
        };
        self.table = Some((block, Vec::new()));
    }

    /// A cell's spans (gathered as a paragraph) go to the row being filled.
    pub(super) fn cell_end(&mut self) {
        let spans = self
            .cur
            .take()
            .and_then(|mut b| super::spans_mut(&mut b).map(std::mem::take))
            .unwrap_or_default();
        if let Some((_, row)) = self.table.as_mut() {
            row.push(spans);
        }
    }

    /// The first row read is the header; the rest are rows.
    pub(super) fn row_end(&mut self) {
        let Some((Block::Table { head, rows, .. }, row)) = self.table.as_mut() else {
            return;
        };
        let row = std::mem::take(row);
        if head.is_empty() {
            *head = row;
        } else {
            rows.push(row);
        }
    }

    pub(super) fn table_end(&mut self) {
        if let Some((block, _)) = self.table.take() {
            self.out.push(block);
        }
    }
}
