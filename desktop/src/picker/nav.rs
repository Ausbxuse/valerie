//! The agent navigator's model (Alt-', iter-864's "yazi with fzf inside"): the agents grouped by
//! category, the selected group's agents, the selected agent. Normal mode is yazi's keys (h/l
//! columns, j/k, gg/G, Enter opens, Esc/q close); `i` or `/` types a filter over name and
//! category that narrows both columns (Enter opens the top hit; Esc keeps the filter, a second
//! Esc clears it). No gpui.

use valerie_proto::{Agent, AgentId, Status};

use super::rank::Query;

/// The categories in the first column's order.
pub const CATEGORIES: [&str; 5] = ["code", "writing", "system", "planning", "other"];

/// An agent's category, from its folder: `~/src/**` code, `~/doc/**` writing, a path naming
/// nix-config system, `~/org` or a path naming org planning, anything else other.
pub fn category(cwd: &str) -> &'static str {
    let rel = home_rel(cwd);
    let under = |dir: &str| rel.is_some_and(|r| r == dir || r.starts_with(&format!("{dir}/")));
    let parts: Vec<&str> = cwd.split('/').filter(|p| !p.is_empty()).collect();
    if parts.iter().any(|p| p.contains("nix-config")) {
        "system"
    } else if under("src") {
        "code"
    } else if under("doc") {
        "writing"
    } else if under("org") || parts.iter().any(|p| p.contains("org")) {
        "planning"
    } else {
        "other"
    }
}

/// `cwd` from its home (`/home/<user>`, `/Users/<user>`, `/root`, `~`), if under one.
fn home_rel(cwd: &str) -> Option<&str> {
    let cwd = cwd.trim_end_matches('/');
    if let Some(r) = cwd
        .strip_prefix("~/")
        .or_else(|| cwd.strip_prefix("/root/"))
    {
        return Some(r);
    }
    let r = cwd
        .strip_prefix("/home/")
        .or_else(|| cwd.strip_prefix("/Users/"))?;
    r.split_once('/').map(|(_, r)| r)
}

/// A listed agent: its index in the list, its score, the matched chars of its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub at: usize,
    pub score: u32,
    pub hits: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: &'static str,
    pub items: Vec<Listed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
}

/// What a key asks of the sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    Stay,
    Close,
    Open(AgentId),
}

pub struct Nav {
    pub agents: Vec<Agent>,
    pub mode: Mode,
    pub query: String,
    /// The focused column: 0 the groups, 1 the agents.
    pub col: u8,
    pub g: usize,
    pub i: usize,
    /// A `g` waits for its second (`gg`).
    pending_g: bool,
}

impl Nav {
    /// The navigator over `agents`, on the open one.
    pub fn new(agents: Vec<Agent>, open: Option<AgentId>) -> Nav {
        let mut nav = Nav {
            agents,
            mode: Mode::Normal,
            query: String::new(),
            col: 1,
            g: 0,
            i: 0,
            pending_g: false,
        };
        if let Some(id) = open {
            nav.select(&id);
        }
        nav
    }

    /// The agent list changed: the selection stays on its agent.
    pub fn set_agents(&mut self, agents: Vec<Agent>) {
        if agents == self.agents {
            return;
        }
        let was = self.selected().map(Agent::id);
        self.agents = agents;
        if let Some(id) = was {
            self.select(&id);
        }
        self.clamp();
    }

    /// The columns: with a filter only the groups with hits, best first; else every
    /// category that has agents, in list order.
    pub fn groups(&self) -> Vec<Group> {
        let mut q = Query::text(self.query.trim());
        let listed: Vec<(&'static str, Listed)> = (self.agents.iter().enumerate())
            .filter_map(|(at, a)| {
                let cat = category(&a.cwd);
                let (score, hits) = q.find(&format!("{} {cat}", a.name))?;
                let n = a.name.chars().count();
                let hits = hits.into_iter().filter(|&h| h < n).collect();
                Some((cat, Listed { at, score, hits }))
            })
            .collect();
        let group = |name: &'static str| {
            let mut items: Vec<Listed> = (listed.iter().filter(|(c, _)| *c == name))
                .map(|(_, l)| l.clone())
                .collect();
            items.sort_by(|a, b| b.score.cmp(&a.score).then(a.at.cmp(&b.at)));
            (!items.is_empty()).then_some(Group { name, items })
        };
        CATEGORIES.into_iter().filter_map(group).collect()
    }

    pub fn selected(&self) -> Option<&Agent> {
        let gs = self.groups();
        let at = gs.get(self.g)?.items.get(self.i)?.at;
        self.agents.get(at)
    }

    /// The best hit over every group (with no filter: the selected agent).
    fn top_hit(&self) -> Option<AgentId> {
        if self.query.trim().is_empty() {
            return self.selected().map(Agent::id);
        }
        let gs = self.groups();
        let all = gs.iter().flat_map(|g| g.items.iter());
        let best = all.max_by(|a, b| a.score.cmp(&b.score).then(b.at.cmp(&a.at)))?;
        Some(self.agents[best.at].id())
    }

    pub fn select(&mut self, id: &AgentId) {
        for (g, group) in self.groups().iter().enumerate() {
            if let Some(i) = group
                .items
                .iter()
                .position(|l| self.agents[l.at].id() == *id)
            {
                (self.g, self.i) = (g, i);
                return;
            }
        }
    }

    fn clamp(&mut self) {
        let gs = self.groups();
        self.g = self.g.min(gs.len().saturating_sub(1));
        let n = gs.get(self.g).map_or(0, |g| g.items.len());
        self.i = self.i.min(n.saturating_sub(1));
    }

    /// The filter changed: the selection goes to the top hit.
    fn requery(&mut self) {
        if let Some(id) = self.top_hit() {
            self.select(&id);
        }
        self.clamp();
    }

    fn step(&mut self, by: isize, to_end: Option<bool>) {
        let gs = self.groups();
        let len = match self.col {
            0 => gs.len(),
            _ => gs.get(self.g).map_or(0, |g| g.items.len()),
        };
        if len == 0 {
            return;
        }
        let cur = if self.col == 0 { self.g } else { self.i };
        let next = match to_end {
            Some(true) => len - 1,
            Some(false) => 0,
            None => (cur as isize + by).clamp(0, len as isize - 1) as usize,
        };
        if self.col == 1 {
            self.i = next;
        } else if next != self.g {
            (self.g, self.i) = (next, 0);
        }
    }

    /// A key: its name (`j`, `G`, `escape`, `enter`, `backspace`) and the text it types.
    pub fn key(&mut self, key: &str, text: Option<&str>) -> Out {
        match self.mode {
            Mode::Insert => self.insert_key(key, text),
            Mode::Normal => self.normal_key(key),
        }
    }

    fn insert_key(&mut self, key: &str, text: Option<&str>) -> Out {
        match key {
            "escape" => self.mode = Mode::Normal,
            "enter" => return self.top_hit().map_or(Out::Stay, Out::Open),
            "backspace" => {
                self.query.pop();
                self.requery();
            }
            "down" => self.step(1, None),
            "up" => self.step(-1, None),
            _ => {
                let typed = text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control));
                if let Some(t) = typed {
                    self.query.push_str(t);
                    self.requery();
                }
            }
        }
        Out::Stay
    }

    fn normal_key(&mut self, key: &str) -> Out {
        let g = std::mem::take(&mut self.pending_g);
        match key {
            "escape" if !self.query.is_empty() => {
                self.query.clear();
                self.requery();
            }
            "escape" | "q" => return Out::Close,
            "enter" => return self.selected().map_or(Out::Stay, |a| Out::Open(a.id())),
            "i" | "/" => self.mode = Mode::Insert,
            "h" | "left" => self.col = 0,
            "l" | "right" => self.col = 1,
            "j" | "down" => self.step(1, None),
            "k" | "up" => self.step(-1, None),
            "G" => self.step(0, Some(true)),
            "g" if g => self.step(0, Some(false)),
            "g" => self.pending_g = true,
            _ => {}
        }
        Out::Stay
    }
}

/// The word for an agent's state, as the preview says it.
pub fn state_word(s: Status) -> &'static str {
    match s {
        Status::Idle => "idle",
        Status::Busy => "working",
        Status::Waiting => "asks for you",
    }
}
