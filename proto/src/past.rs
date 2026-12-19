//! The past sessions' wire types: each Claude Code transcript under `~/.claude/projects` as a
//! row (project, title, last change, first prompt), the list newest first, and its preview.

use serde::{Deserialize, Serialize};

use crate::Message;

/// One past session.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Past {
    /// Claude Code's session id (the transcript's file name), what `claude --resume` takes.
    pub session: String,
    /// The folder it ran in.
    pub cwd: String,
    /// Its title (Claude Code's summary or the name given), else empty.
    pub title: String,
    /// The first thing the user asked.
    pub prompt: String,
    /// When its transcript last changed (unix seconds).
    pub updated: u64,
    /// How many user and assistant entries it holds.
    pub messages: u32,
    /// The machine it ran on (a hub lists its workers' sessions too).
    #[serde(default)]
    pub host: String,
    /// With searched words: the first message holding them all, cut to a line around them.
    #[serde(default)]
    pub hit: String,
}

/// `GET /past` (`?q=` keeps the sessions whose text holds every word): newest first, a
/// hub's own with every worker's.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Pasts {
    pub items: Vec<Past>,
}

/// `GET /past/{session}`: its last messages, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Preview {
    pub messages: Vec<Message>,
}

/// `GET /agents/{pid}/earlier`: the messages of a running agent's conversation before those the
/// phone holds, oldest first; `from` is the first one's place in the whole conversation (0: there
/// is nothing before it).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Earlier {
    pub messages: Vec<Message>,
    pub from: usize,
}

/// Messages a page of [`Earlier`] holds at most.
pub const PAGE: usize = 100;

/// Rows a list holds at most.
pub const ROWS: usize = 300;

/// The machines' lists as one, newest first, at most [`ROWS`] long.
pub fn merge(lists: Vec<Vec<Past>>) -> Pasts {
    let mut items: Vec<Past> = lists.into_iter().flatten().collect();
    items.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.host.cmp(&b.host)));
    items.truncate(ROWS);
    Pasts { items }
}

/// `GET /past` finding `words`: the path with them as its `?q=` (every byte but the unreserved
/// ones as `%XX`).
pub fn find(words: &str) -> String {
    let keep = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    let at = |b: u8| match keep(b) {
        true => (b as char).to_string(),
        false => format!("%{b:02X}"),
    };
    let q: String = words.bytes().map(at).collect();
    format!("{}?q={q}", crate::routes::PAST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_merge_newest_first() {
        let p = |host: &str, updated| Past {
            host: host.into(),
            updated,
            ..Past::default()
        };
        let merged = merge(vec![vec![p("hub1", 9), p("hub1", 2)], vec![p("gpu", 5)]]);
        let order: Vec<_> = merged
            .items
            .iter()
            .map(|p| (p.host.as_str(), p.updated))
            .collect();
        assert_eq!(order, [("hub1", 9), ("gpu", 5), ("hub1", 2)]);
    }

    #[test]
    fn words_travel_in_the_query() {
        assert_eq!(super::find("a b/é&"), "/past?q=a%20b%2F%C3%A9%26");
        assert_eq!(super::find(""), "/past?q=");
    }
}
