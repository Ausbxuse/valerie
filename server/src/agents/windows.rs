//! The agents' tmux windows: each agent is named as the window it is in (what the user called it,
//! and what iter-864's rail showed) and listed in the windows' own order.

use std::collections::HashMap;
use std::process::{Command, Stdio};

use super::list::Session;

const FORMAT: &str = "#{pane_id}\t#{session_name}\t#{window_index}\t#{window_name}";
/// Names tmux gives a window by itself: they say nothing, the agent's own name stays.
const UNNAMED: [&str; 8] = ["", "zsh", "bash", "fish", "sh", "tmux", "claude", "codex"];

/// Where a pane is: its tmux session, its window's number and name.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    session: String,
    index: u32,
    name: String,
}

/// Names each agent after its window and puts them in the windows' order, those outside tmux last.
pub fn apply(list: &mut [Session]) {
    let mut places = HashMap::new();
    for s in list.iter().filter(|s| s.pane().is_some()) {
        places
            .entry(s.socket.clone())
            .or_insert_with_key(|socket| read(socket));
    }
    place(list, &places);
}

fn place(list: &mut [Session], places: &HashMap<String, HashMap<String, Place>>) {
    let at = |s: &Session| places.get(&s.socket)?.get(s.pane()?).cloned();
    for s in list.iter_mut() {
        let named = at(s).filter(|p| !UNNAMED.contains(&p.name.as_str()));
        if let Some(p) = named {
            s.name = p.name;
        }
    }
    list.sort_by_cached_key(|s| {
        let p = at(s);
        (p.is_none(), p, s.name.clone(), s.pid)
    });
}

/// Every pane on the tmux server at `socket` (none when it does not answer).
fn read(socket: &str) -> HashMap<String, Place> {
    let mut cmd = Command::new("tmux");
    if !socket.is_empty() {
        cmd.args(["-S", socket]);
    }
    let cmd = cmd.args(["list-panes", "-a", "-F", FORMAT]);
    let out = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output();
    let text = out.map_or_else(|_| Vec::new(), |o| o.stdout);
    parse(&String::from_utf8_lossy(&text))
}

fn parse(text: &str) -> HashMap<String, Place> {
    let pane = |line: &str| {
        let mut f = line.splitn(4, '\t');
        let (pane, session) = (f.next()?.to_owned(), f.next()?.to_owned());
        let index = f.next()?.parse().ok()?;
        let name = f.next()?.trim().to_owned();
        let place = Place {
            session,
            index,
            name,
        };
        Some((pane, place))
    };
    text.lines().filter_map(pane).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_take_their_windows_names_and_order() {
        let agent = |pid: u32, name: &str, tmux: &str| -> Session {
            let mut s: Session = serde_json::from_value(serde_json::json!({
                "pid": pid, "cwd": "/w", "name": name, "tmux": tmux
            }))
            .unwrap();
            s.socket = "/s".into();
            s
        };
        let mut list = vec![
            agent(1, "valkrie-37", "main:@36.%40"),
            agent(2, "nix-config-d3", "main:@0.%0"),
            agent(3, "conf-9a", "main:@5.%8"),
            agent(4, "loose", ""),
        ];
        let panes = "%0\tmain\t9\tzsh\n%8\tmain\t1\tconf\n%40\tmain\t5\tValkrie: filesend\n";
        let places = HashMap::from([("/s".to_owned(), parse(panes))]);
        place(&mut list, &places);
        let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["conf", "Valkrie: filesend", "nix-config-d3", "loose"]
        );
    }
}
