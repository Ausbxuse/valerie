//! Background shells' output while their rows are open: each open shell step follows its output
//! file on the agent's machine (`routes::SHELL_OUTPUT`, sent as the file grows) and shows the
//! file's end as its body.

use std::collections::{HashMap, HashSet};

use gpui::{Context, Task};
use valerie_proto::{Event, routes};

use super::steps::{Body, Row, Step};
use super::view::AgentsView;
use crate::client;

/// The followed output files and the end each last sent (kept after its row shuts, so it opens
/// again on it).
#[derive(Default)]
pub struct Outputs {
    follows: HashMap<String, Task<()>>,
    ends: HashMap<String, String>,
}

impl Outputs {
    /// The end each file last sent.
    pub fn ends(&self) -> &HashMap<String, String> {
        &self.ends
    }

    /// Forgets every file (another agent opened).
    pub fn clear(&mut self) {
        *self = Outputs::default();
    }
}

/// The output files of the open shell steps among `rows`.
pub fn wanted(rows: &[Row], opened: &HashSet<String>) -> HashSet<String> {
    let open = |s: &&Step| !s.output_file.is_empty() && opened.contains(&s.key);
    steps(rows)
        .filter(open)
        .map(|s| s.output_file.clone())
        .collect()
}

/// Each shell step whose file sent an end shows that end as its output.
pub fn show(rows: &mut [Row], ends: &HashMap<String, String>) {
    for row in rows {
        let steps = match &mut row.body {
            Body::Step(step) => std::slice::from_mut(step),
            Body::Group { steps, .. } => steps.as_mut_slice(),
            _ => continue,
        };
        for step in steps {
            let end = ends.get(&step.output_file).filter(|e| !e.trim().is_empty());
            if let Some(end) = end {
                step.output.clone_from(end);
            }
        }
    }
}

fn steps(rows: &[Row]) -> impl Iterator<Item = &Step> {
    rows.iter().flat_map(|row| match &row.body {
        Body::Step(step) => std::slice::from_ref(step),
        Body::Group { steps, .. } => steps.as_slice(),
        _ => &[],
    })
}

impl AgentsView {
    /// Follows the output files of the shell steps shown open, and only those.
    pub(super) fn sync_outputs(&mut self, cx: &mut Context<Self>) {
        let wanted = wanted(&self.rows, &self.opened);
        self.outputs.follows.retain(|file, _| wanted.contains(file));
        let Some(id) = self.state.open.clone() else {
            return;
        };
        for file in wanted {
            if self.outputs.follows.contains_key(&file) {
                continue;
            }
            let (route, at) = (id.route(&routes::shell_output(&file)), file.clone());
            let follow = client::stream(route, cx, move |v: &mut Self, event, cx| {
                if let Event::ShellOutput(end) = event {
                    v.outputs.ends.insert(at.clone(), end);
                    v.refresh();
                    cx.notify();
                }
            });
            self.outputs.follows.insert(file, follow);
        }
    }
}

#[cfg(test)]
#[path = "shell_out_tests.rs"]
mod tests;
