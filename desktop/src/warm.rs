//! Sheets that open whole: each list's last answer kept in memory (`Kept`: shown at once, read
//! again behind), and a sheet kept off the screen until its list is there (`Hold`, at most
//! `LIMIT`), so its first frame is its full one.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui::{AppContext as _, Context};

/// How long a sheet whose list was never read waits for it before it shows without.
const LIMIT: Duration = Duration::from_millis(80);
/// Answers kept per list (an agent's models, a folder's commits): the oldest goes.
const KEEP: usize = 16;

/// The last answers of one list, by what was asked.
pub struct Kept<K, T>(Mutex<Vec<(K, T)>>);

impl<K: PartialEq, T: Clone> Kept<K, T> {
    pub const fn empty() -> Self {
        Kept(Mutex::new(Vec::new()))
    }

    pub fn get(&self, key: &K) -> Option<T> {
        let kept = self.0.lock().expect("kept lists");
        kept.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    /// The newest answer that will do.
    pub fn newest(&self, will_do: impl Fn(&T) -> bool) -> Option<T> {
        let kept = self.0.lock().expect("kept lists");
        let found = kept.iter().rev().find(|(_, v)| will_do(v));
        found.map(|(_, v)| v.clone())
    }

    pub fn put(&self, key: K, value: T) {
        let mut kept = self.0.lock().expect("kept lists");
        kept.retain(|(k, _)| *k != key);
        if kept.len() == KEEP {
            kept.remove(0);
        }
        kept.push((key, value));
    }
}

/// The kept answer for `key`, to open with; `read` runs off the main thread and its fresh answer
/// is kept and handed to `on`.
pub fn open<V, K, T>(
    kept: &'static Kept<K, T>,
    key: K,
    read: impl FnOnce() -> Result<T, String> + Send + 'static,
    cx: &mut Context<V>,
    on: impl FnOnce(&mut V, Result<T, String>, &mut Context<V>) + 'static,
) -> Option<T>
where
    V: 'static,
    K: PartialEq + Send + 'static,
    T: Clone + Send + 'static,
{
    let had = kept.get(&key);
    let job = cx.background_spawn(async move {
        let fresh = read();
        if let Ok(v) = &fresh {
            kept.put(key, v.clone());
        }
        fresh
    });
    cx.spawn(async move |this, cx| {
        let fresh = job.await;
        let _ = this.update(cx, |v, cx| {
            on(v, fresh, cx);
            cx.notify();
        });
    })
    .detach();
    had
}

/// A sheet waiting for its list: nothing of it shows until the list is there or `LIMIT` passed.
/// It is laid out and has the keys meanwhile (draw it at no opacity).
pub struct Hold(Option<Instant>);

impl Hold {
    pub fn new<V: 'static>(cx: &mut Context<V>) -> Hold {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LIMIT).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
        Hold(Some(Instant::now() + LIMIT))
    }

    /// Whether the sheet still waits, its list there or not (`ready`); once over, over.
    pub fn waits(&mut self, ready: bool) -> bool {
        if ready || self.0.is_some_and(|until| Instant::now() >= until) {
            self.0 = None;
        }
        self.0.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_answer_is_kept_by_what_was_asked() {
        let kept = Kept::empty();
        assert_eq!(kept.get(&0), None);
        for n in 0..=KEEP {
            kept.put(n, "old");
        }
        kept.put(1, "new");
        assert_eq!(kept.get(&0), None, "the oldest goes");
        assert_eq!((kept.get(&1), kept.get(&2)), (Some("new"), Some("old")));
    }

    #[test]
    fn a_sheet_waits_for_its_list_but_not_long() {
        let soon = || Hold(Some(Instant::now() + Duration::from_secs(60)));
        let mut h = soon();
        assert!(h.waits(false));
        assert!(!h.waits(true), "the list came");
        assert!(!h.waits(false), "a shown sheet is never hidden again");
        let mut late = Hold(Some(Instant::now()));
        assert!(!late.waits(false), "past the limit it shows without");
    }
}
