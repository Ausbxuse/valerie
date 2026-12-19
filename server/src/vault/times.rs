//! Home.times, the file beside Home.md where the phone keeps when each jot was written and
//! ticked (`Times.kt`): `2026-12-13 14:02<TAB>words`, `2026-12-13 14:05<TAB>done<TAB>words`.
//! Pure: reading it, and the entries a change adds.

use std::collections::HashMap;

use super::model::Change;
use super::words;

/// What Home.times says: when each line was first written, and its latest tick.
#[derive(Debug, Default, PartialEq)]
pub struct Times {
    pub written: HashMap<String, String>,
    /// A line's latest tick: when, and whether it was ticked (true) or unticked.
    pub ticks: HashMap<String, (String, bool)>,
}

pub fn read(text: &str) -> Times {
    let mut t = Times::default();
    for l in text.lines() {
        let parts: Vec<&str> = l.splitn(3, '\t').collect();
        let when = parts[0];
        if parts.len() < 2 || chrono::NaiveDateTime::parse_from_str(when, "%Y-%m-%d %H:%M").is_err()
        {
            continue;
        }
        if let [_, state @ ("done" | "open"), words] = parts[..] {
            let k = words.trim().to_string();
            if !k.is_empty() && t.ticks.get(&k).is_none_or(|(at, _)| when >= at.as_str()) {
                t.ticks.insert(k, (when.into(), state == "done"));
            }
            continue;
        }
        let k = parts[1..].join("\t").trim().to_string();
        if !k.is_empty() {
            t.written.entry(k).or_insert_with(|| when.into());
        }
    }
    t
}

impl Times {
    /// The day a ticked task was done: its `✅ date`, else its last tick.
    pub fn done_on(&self, raw: &str) -> Option<String> {
        if words::task(raw) != Some(true) {
            return None;
        }
        if let Some(d) = words::done_date(raw) {
            return Some(d.into());
        }
        let (at, done) = self.ticks.get(&words::key(raw))?;
        done.then(|| at[..10].to_string())
    }

    /// The entries `change`, made at `now` (`YYYY-MM-DD HH:MM`), adds: a new line's words with
    /// when it was written (an edit keeps the old time), and a tick or untick.
    pub fn entries(&self, change: &Change, now: &str) -> String {
        let mut out = String::new();
        let (was, line) = match change {
            Change::Added(line) => (None, line),
            Change::Edited { was, now } => (Some(was), now),
            _ => return out,
        };
        let k = words::key(line);
        let new_words = was.is_none_or(|w| words::key(w) != k);
        if new_words && !k.is_empty() && !self.written.contains_key(&k) {
            let old = was.and_then(|w| self.written.get(&words::key(w)));
            out += &format!("{}\t{k}\n", old.map_or(now, |s| s.as_str()));
        }
        let before = was.and_then(|w| words::task(w));
        match (before, words::task(line)) {
            (b, Some(done)) if b != Some(done) && (done || b.is_some()) => {
                let state = if done { "done" } else { "open" };
                out += &format!("{now}\t{state}\t{k}\n");
            }
            // A ticked task reworded keeps the day it was done.
            (Some(true), Some(true)) => {
                let old = was.map(|w| words::key(w)).filter(|o| *o != k);
                if let Some((at, true)) = old.and_then(|o| self.ticks.get(&o)) {
                    out += &format!("{at}\tdone\t{k}\n");
                }
            }
            _ => {}
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMES: &str = "2026-12-01 09:00\tTea\n2026-12-02 08:00\tdone\tTea\n\
        2026-12-03 08:00\topen\tTea\n2026-12-04 08:00\tdone\tTea\nnot a line\n\
        2026-12-05 08:00\tTea\n";

    #[test]
    fn the_first_write_and_the_last_tick() {
        let t = read(TIMES);
        assert_eq!(t.written["Tea"], "2026-12-01 09:00");
        assert_eq!(t.ticks["Tea"], ("2026-12-04 08:00".into(), true));
        assert_eq!(
            t.done_on("- [x] Tea ➕ 2026-11-30").as_deref(),
            Some("2026-12-04")
        );
        assert_eq!(
            t.done_on("- [x] Tea ✅ 2026-12-09").as_deref(),
            Some("2026-12-09")
        );
        assert_eq!(t.done_on("- [ ] Tea"), None, "open: not done");
        assert_eq!(t.done_on("- [x] Milk"), None, "no tick known");
    }

    #[test]
    fn what_a_change_notes() {
        let t = read(TIMES);
        let now = "2026-12-13 14:02";
        let edit = |was: &str, now_: &str| Change::Edited {
            was: was.into(),
            now: now_.into(),
        };
        let cases = [
            (
                Change::Added("- [ ] Milk".into()),
                "2026-12-13 14:02\tMilk\n",
            ),
            (Change::Added("- [ ] Tea".into()), ""),
            (
                edit("- [ ] Tea", "- [x] Tea"),
                "2026-12-13 14:02\tdone\tTea\n",
            ),
            (
                edit("- [x] Tea", "- [ ] Tea"),
                "2026-12-13 14:02\topen\tTea\n",
            ),
            (
                edit("- [ ] Bread", "- [x] Bread"),
                "2026-12-13 14:02\tdone\tBread\n",
            ),
            (
                edit("- [ ] Tea", "- [ ] Green tea"),
                "2026-12-01 09:00\tGreen tea\n",
            ),
            (
                edit("- [x] Tea", "- [x] Green tea"),
                "2026-12-01 09:00\tGreen tea\n2026-12-04 08:00\tdone\tGreen tea\n",
            ),
            (Change::Removed("- [ ] Tea".into()), ""),
        ];
        for (change, want) in cases {
            assert_eq!(t.entries(&change, now), want, "{change:?}");
        }
    }
}
