//! `Alt-\``, iter-864's terminal drawer in the strip: the window's terminal used last, brought
//! beside the focused column (a new one when it has none); from a terminal, back to the column
//! used before it.

use gpui::{Context, Window};

use super::strip::AGENT;
use super::view::Shell;

/// Where the drawer goes: from a terminal the column left last (else the agent's); elsewhere
/// the terminal left last, else the newest; `None`: open one.
pub fn target(focused: u64, back: Option<u64>, terms: &[u64]) -> Option<u64> {
    if terms.contains(&focused) {
        return Some(back.filter(|b| !terms.contains(b)).unwrap_or(AGENT));
    }
    back.filter(|b| terms.contains(b)).or(terms.last().copied())
}

impl Shell {
    pub(super) fn drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let terms: Vec<u64> = self.terms.iter().map(|(id, _)| *id).collect();
        match target(self.strip.focused(), self.strip.back(), &terms) {
            Some(id) if terms.contains(&id) => {
                self.strip.bring_beside(id);
                self.settle(window, cx);
            }
            Some(id) => {
                self.strip.focus(id);
                self.settle(window, cx);
            }
            None => self.new_terminal(window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::target;

    #[test]
    fn to_the_terminal_used_last_and_back() {
        for (focused, back, terms, want) in [
            (0, None, vec![], None),
            (0, None, vec![3, 5], Some(5)),
            (0, Some(3), vec![3, 5], Some(3)),
            (7, Some(3), vec![3, 5], Some(3)),
            (5, Some(7), vec![3, 5], Some(7)),
            (5, Some(3), vec![3, 5], Some(0)),
            (5, None, vec![3, 5], Some(0)),
        ] {
            assert_eq!(target(focused, back, &terms), want, "{focused} {back:?}");
        }
    }
}
