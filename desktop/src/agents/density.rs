//! `zi`: the thread's density (iter-864's `detailed`). Compact (the default) folds runs of quiet
//! steps into one line; detailed shows every step on its own line, with edits' diffs and
//! failures open unless closed by hand.

use std::collections::HashSet;

use gpui::Context;
use valerie_proto::ToolState;

use super::steps::{Body, Row, Step};
use super::view::AgentsView;

#[derive(Default)]
pub struct Density {
    pub detailed: bool,
    /// Steps already opened by the detailed density: one closed by hand stays closed.
    defaulted: HashSet<String>,
}

/// Whether the detailed density opens a step: an edit's diff or a failure with a body.
pub fn opens(step: &Step) -> bool {
    let diff = step.diff.as_ref().is_some_and(|d| !d.lines.is_empty());
    step.expandable() && (diff || step.state == ToolState::Failed)
}

/// The rows with every folded run laid out again, one step to a row.
pub fn unfold(rows: Vec<Row>) -> Vec<Row> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        match row.body {
            Body::Group { steps, .. } => out.extend(steps.into_iter().map(|s| Row {
                key: s.key.clone(),
                body: Body::Step(s),
            })),
            body => out.push(Row { key: row.key, body }),
        }
    }
    out
}

impl Density {
    /// The rows as this density shows them; the detailed one opens (in `opened`) the steps it
    /// opens by default, each once.
    pub fn apply(&mut self, rows: Vec<Row>, opened: &mut HashSet<String>) -> Vec<Row> {
        if !self.detailed {
            return rows;
        }
        let rows = unfold(rows);
        for row in &rows {
            if let Body::Step(s) = &row.body
                && opens(s)
                && self.defaulted.insert(s.key.clone())
            {
                opened.insert(s.key.clone());
            }
        }
        rows
    }
}

impl AgentsView {
    /// `zi`: switches between the compact and the detailed density, every step closed again.
    pub(super) fn toggle_density(&mut self, cx: &mut Context<Self>) {
        self.density.detailed = !self.density.detailed;
        self.density.defaulted.clear();
        self.opened.clear();
        self.refresh();
        self.redraw_all();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::{Message, Role, Tool, ToolKind};

    fn read(id: &str) -> Message {
        let mut m = Message::said(Role::Tool, "Read a.rs");
        m.tool = Some(Tool {
            id: id.into(),
            kind: ToolKind::Read,
            state: ToolState::Done,
            output: "x".into(),
            ..Default::default()
        });
        m
    }

    #[test]
    fn detailed_lays_runs_out_and_opens_failures_once() {
        let mut failed = read("3");
        failed.tool.as_mut().unwrap().state = ToolState::Failed;
        let msgs = [read("1"), read("2"), failed];
        let keys = |rows: &[Row]| rows.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
        let compact = super::super::steps::rows(&msgs);
        assert_eq!(keys(&compact), ["g:1", "t:3"]);
        let mut d = Density {
            detailed: true,
            ..Default::default()
        };
        let mut opened = HashSet::new();
        let rows = d.apply(compact.clone(), &mut opened);
        assert_eq!(keys(&rows), ["t:1", "t:2", "t:3"]);
        assert_eq!(opened, HashSet::from(["t:3".to_owned()]));
        // closed by hand: the next rebuild leaves it closed
        opened.clear();
        d.apply(compact, &mut opened);
        assert!(opened.is_empty());
    }
}
