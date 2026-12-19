//! `[p` / `]p` and the prompts rail's clicks: the view jumps to your previous / next prompt in
//! the thread (iter-864's `step`), its bubble's row at the view's top.

use gpui::{ListOffset, px};

use super::steps::Body;
use super::view::AgentsView;

/// The prompt row before (`next` false) or after the view's top, at row `top` scrolled
/// `into` px into it; `users` are the prompt rows' indices in order.
pub fn step(users: &[usize], top: usize, into: f32, next: bool) -> Option<usize> {
    match next {
        true => users.iter().copied().find(|&u| u > top),
        false => users
            .iter()
            .copied()
            .rfind(|&u| u < top || (u == top && into > 1.0)),
    }
}

impl AgentsView {
    /// The rows of your prompts (sent, sending or queued), in order.
    pub(super) fn prompt_rows(&self) -> Vec<usize> {
        let user = |(_, r): &(usize, &super::steps::Row)| {
            matches!(r.body, Body::User(_) | Body::Unsent(..))
        };
        self.rows
            .iter()
            .enumerate()
            .filter(user)
            .map(|(i, _)| i)
            .collect()
    }

    /// Goes to the previous or next prompt; false when there is none that way.
    pub(super) fn step_prompt(&mut self, next: bool) -> bool {
        let top = self.list.logical_scroll_top();
        let into = f32::from(top.offset_in_item);
        let Some(ix) = step(&self.prompt_rows(), top.item_ix, into, next) else {
            return false;
        };
        self.go_prompt(ix);
        true
    }

    /// Puts row `ix`'s bubble at the view's top.
    pub(super) fn go_prompt(&mut self, ix: usize) {
        self.list.scroll_to(ListOffset {
            item_ix: ix,
            offset_in_item: px(0.0),
        });
        self.follow.0 = false;
        self.place.back_to = None;
    }
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn steps_between_prompts() {
        let users = [2, 7, 12];
        let cases = [
            // (top row, px into it, next, where to)
            (0, 0.0, true, Some(2)),
            (2, 0.0, true, Some(7)),
            (2, 0.0, false, None),
            (2, 30.0, false, Some(2)),
            (9, 5.0, false, Some(7)),
            (12, 0.0, true, None),
            (12, 0.0, false, Some(7)),
            (20, 0.0, false, Some(12)),
        ];
        for (top, into, next, want) in cases {
            assert_eq!(step(&users, top, into, next), want, "{top} {into} {next}");
        }
    }
}
