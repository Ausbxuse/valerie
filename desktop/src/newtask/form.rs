//! The new-task sheet's form, key by key (no gpui): the project query and its matches, claude
//! or codex, and the first prompt; Tab walks the fields, Enter asks for the task, then starts it.

use valerie_proto::launch::{Launch, Runtime};

use crate::agents::composer::{Composer, Key, edit_key};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Field {
    #[default]
    Project,
    Agent,
    Prompt,
}

const ORDER: [Field; 3] = [Field::Project, Field::Agent, Field::Prompt];

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// Not the form's key.
    Ignored,
    Changed,
    /// Start the task: `Form::task` has it.
    Launch,
    Close,
}

#[derive(Debug, Default)]
pub struct Form {
    pub field: Field,
    /// Every project, the preferred ones first, each once.
    pub projects: Vec<String>,
    pub query: Composer,
    /// Indices into `projects` that match the query, in order.
    pub matches: Vec<usize>,
    /// The highlighted match.
    pub sel: usize,
    pub runtime: Runtime,
    pub prompt: Composer,
}

impl Form {
    pub fn new(projects: Vec<String>) -> Form {
        let mut form = Form::default();
        form.add(projects);
        form
    }

    /// Adds the projects not listed yet, at the end.
    pub fn add(&mut self, projects: Vec<String>) {
        let had = self.projects.len();
        for p in projects {
            let p = trimmed(&p).to_owned();
            if !p.is_empty() && !self.projects.contains(&p) {
                self.projects.push(p);
            }
        }
        // nothing new: the selection stays where the keys put it
        if self.projects.len() > had {
            self.refilter();
        }
    }

    pub fn project(&self) -> Option<&str> {
        let at = *self.matches.get(self.sel)?;
        Some(&self.projects[at])
    }

    /// The task to start, once a project is chosen and the prompt has words.
    pub fn task(&self) -> Option<Launch> {
        let prompt = self.prompt.text.trim();
        if prompt.is_empty() {
            return None;
        }
        Some(Launch {
            cwd: self.project()?.to_owned(),
            runtime: self.runtime,
            prompt: prompt.to_owned(),
            resume: None,
        })
    }

    /// The task started but the sheet stays (no agent to open yet): its prompt is spent, so a
    /// second Enter can't start it again.
    pub fn started(&mut self) {
        self.prompt = Composer::default();
        self.field = Field::Prompt;
    }

    /// The draft that typed text goes into, if the field takes text.
    pub fn draft(&mut self) -> Option<&mut Composer> {
        match self.field {
            Field::Project => Some(&mut self.query),
            Field::Prompt => Some(&mut self.prompt),
            Field::Agent => None,
        }
    }

    /// Typed or committed text (keyboard or input method); one line.
    pub fn type_text(&mut self, text: &str) {
        let text = text.replace(['\r', '\n'], " ");
        if let Some(draft) = self.draft() {
            draft.cancel_preedit();
            draft.key(Key::Char(&text));
        }
        self.typed();
    }

    /// `key` is gpui's key name ("enter", "tab", "a"); `None` when the input handler takes it.
    pub fn key(&mut self, key: &str, ctrl: bool, shift: bool) -> Out {
        match (ctrl, key) {
            (false, "tab") => self.step(if shift { -1 } else { 1 }),
            (false, "escape") | (true, "c") => return Out::Close,
            (false, "enter") if self.prompt.is_empty() => self.field = Field::Prompt,
            (false, "enter") if self.task().is_some() => return Out::Launch,
            (false, "enter") => self.field = Field::Project,
            (false, "down") | (true, "n" | "j") => self.move_sel(1),
            (false, "up") | (true, "p" | "k") => self.move_sel(-1),
            _ if self.field == Field::Agent => return self.agent_key(key, ctrl),
            _ => return self.edit_key(key, ctrl),
        }
        Out::Changed
    }

    fn agent_key(&mut self, key: &str, ctrl: bool) -> Out {
        let n = Runtime::ALL.len();
        let at = Runtime::ALL
            .iter()
            .position(|r| *r == self.runtime)
            .unwrap_or(0);
        let to = match (ctrl, key) {
            (false, "left" | "h") => (at + n - 1) % n,
            (false, "right" | "l" | "space") => (at + 1) % n,
            (false, k) => match Runtime::ALL.iter().position(|r| r.command().starts_with(k)) {
                Some(i) if k.len() == 1 => i,
                _ => return Out::Ignored,
            },
            _ => return Out::Ignored,
        };
        self.runtime = Runtime::ALL[to];
        Out::Changed
    }

    /// Editing keys of the query or the prompt; printable keys are the input handler's.
    fn edit_key(&mut self, key: &str, ctrl: bool) -> Out {
        let Some(key) = edit_key(key, ctrl) else {
            return Out::Ignored;
        };
        if let Some(draft) = self.draft() {
            draft.key(key);
        }
        self.typed();
        Out::Changed
    }

    fn typed(&mut self) {
        if self.field == Field::Project {
            self.refilter();
        }
    }

    fn step(&mut self, by: isize) {
        let at = ORDER.iter().position(|f| *f == self.field).unwrap_or(0) as isize;
        self.field = ORDER[(at + by).rem_euclid(ORDER.len() as isize) as usize];
    }

    fn move_sel(&mut self, by: isize) {
        let n = self.matches.len() as isize;
        if n > 0 {
            self.sel = (self.sel as isize + by).clamp(0, n - 1) as usize;
        }
    }

    /// The projects whose path holds the query's letters in order (any case), first kept.
    fn refilter(&mut self) {
        let was = self.project().map(str::to_owned);
        let query = self.query.text.to_lowercase();
        let hit = |p: &String| subsequence(&query, &p.to_lowercase());
        self.matches = (0..self.projects.len())
            .filter(|&i| hit(&self.projects[i]))
            .collect();
        let kept = was.and_then(|w| self.matches.iter().position(|&i| self.projects[i] == w));
        self.sel = if query.is_empty() {
            kept.unwrap_or(0)
        } else {
            0
        };
    }
}

fn trimmed(path: &str) -> &str {
    match path.trim_end_matches('/') {
        "" => path,
        p => p,
    }
}

fn subsequence(needle: &str, hay: &str) -> bool {
    let mut hay = hay.chars();
    needle
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| hay.any(|h| h == c))
}

#[cfg(test)]
#[path = "form_tests.rs"]
mod tests;
