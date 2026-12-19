//! Driving Claude Code's own `/model` picker in its pane (iter-864's tmux driver): open it, move
//! with the arrow keys only, read each model's effort levels, apply with `s` (this session only,
//! never Enter, which would save a default), and close it again.

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use valerie_proto::models::{ModelChange, ModelChoice, ModelSettings};

use super::picker::{empty_box, picker, Picker, EFFORTS};
use crate::agents::list::Session;
use crate::agents::send::paste;
use crate::agents::tmux::{screen, tmux};

pub type Refusal = (StatusCode, String);

/// The agent's pane: where the keys go and what is read back.
pub struct Pane<'a> {
    pub session: &'a Session,
    pub pane: &'a str,
}

fn refuse(why: &str) -> Refusal {
    (StatusCode::CONFLICT, why.to_owned())
}

impl Pane<'_> {
    async fn keys(&self, key: &str) {
        drop(tmux(self.session, &["send-keys", "-t", self.pane, key], None).await);
    }

    async fn shown(&self) -> Option<Picker> {
        picker(&screen(self.session, self.pane).await.unwrap_or_default())
    }

    /// The picker once it differs from `before` (its selection or effort), else as it is.
    async fn wait(&self, before: Option<&Picker>, within: Duration) -> Result<Picker, Refusal> {
        let end = Instant::now() + within;
        let mut last = None;
        while Instant::now() < end {
            last = self.shown().await;
            let moved = |p: &Picker| {
                before.is_none_or(|b| (&b.selected, &b.effort) != (&p.selected, &p.effort))
            };
            if last.as_ref().is_some_and(moved) {
                break;
            }
            pause(35).await;
        }
        last.ok_or_else(|| refuse("the model picker didn't show; check the terminal"))
    }

    async fn step(&self, key: &str, now: &Picker) -> Result<Picker, Refusal> {
        self.keys(key).await;
        self.wait(Some(now), Duration::from_millis(300)).await
    }

    /// Moves the selection to the row `label`.
    async fn choose(&self, mut now: Picker, label: &str) -> Result<Picker, Refusal> {
        let at = |p: &Picker, l: &str| p.rows.iter().position(|r| r.label == l);
        let want = at(&now, label).ok_or_else(|| refuse("that model is no longer listed"))?;
        for _ in 0..now.rows.len() {
            if now.selected == label {
                return Ok(now);
            }
            let key = if want > at(&now, &now.selected).unwrap_or(0) {
                "Down"
            } else {
                "Up"
            };
            let before = now.selected.clone();
            now = self.step(key, &now).await?;
            if now.selected == before {
                break;
            }
        }
        Err(refuse("Claude didn't select that model; nothing changed"))
    }

    /// The selected model's effort levels in order (its slider walked right, then left; it may
    /// stop at its ends or wrap around).
    async fn levels(&self, mut now: Picker) -> Result<(Vec<String>, Picker), Refusal> {
        let Some(first) = now.effort.clone() else {
            return Ok((Vec::new(), now));
        };
        let mut levels = vec![first];
        for key in ["Right", "Left"] {
            let mut seen = vec![now.effort.clone().unwrap_or_default()];
            for _ in 0..=EFFORTS.len() {
                now = self.step(key, &now).await?;
                let e = now.effort.clone().filter(|e| EFFORTS.contains(&e.as_str()));
                let e = e.ok_or_else(|| refuse("Claude's effort levels couldn't be read"))?;
                if seen.contains(&e) {
                    break;
                }
                seen.push(e.clone());
                levels.push(e);
            }
        }
        let levels = EFFORTS.iter().filter(|e| levels.iter().any(|s| s == *e));
        Ok((levels.map(|e| e.to_string()).collect(), now))
    }

    /// Every model the picker lists (none it says are unavailable) with its levels.
    async fn catalog(
        &self,
        mut now: Picker,
        effort: Option<&str>,
    ) -> Result<(Vec<ModelChoice>, Picker), Refusal> {
        let mut models = Vec::new();
        for row in now.rows.clone() {
            let d = row.description.to_lowercase();
            if ["not available", "unavailable", "requires usage credits"]
                .iter()
                .any(|w| d.contains(w))
            {
                continue;
            }
            now = self.choose(now, &row.label).await?;
            let efforts;
            (efforts, now) = self.levels(now).await?;
            let keep = effort.filter(|e| efforts.iter().any(|x| x == e));
            let default_effort = keep.map(str::to_owned).or_else(|| efforts.first().cloned());
            let (id, label, description) = (row.label.clone(), row.label, row.description);
            models.push(ModelChoice {
                id,
                label,
                description,
                efforts,
                default_effort,
            });
        }
        Ok((models, now))
    }

    /// Selects `change` in the open picker and applies it with `s`.
    async fn apply(
        &self,
        now: Picker,
        change: &ModelChange,
        models: &[ModelChoice],
    ) -> Result<(), Refusal> {
        let choice = models.iter().find(|m| m.id == change.model);
        let choice = choice.ok_or_else(|| refuse("choose a model this session lists"))?;
        let mut now = self.choose(now, &choice.id).await?;
        let levels = &choice.efforts;
        let at = |e: &Option<String>| e.as_ref().and_then(|e| levels.iter().position(|l| l == e));
        let want = at(&change.effort);
        if levels.is_empty() != want.is_none() {
            return Err(refuse("choose an effort this model offers"));
        }
        for _ in 0..levels.len() {
            if now.effort == change.effort {
                break;
            }
            let key = if want > at(&now.effort) {
                "Right"
            } else {
                "Left"
            };
            now = self.step(key, &now).await?;
        }
        if now.effort != change.effort {
            return Err(refuse("Claude didn't select that effort; nothing changed"));
        }
        self.keys("s").await;
        self.settled(change).await
    }

    /// After `s`: Claude's "Change effort level?" notice for this choice is accepted; done once
    /// the box is empty again.
    async fn settled(&self, change: &ModelChange) -> Result<(), Refusal> {
        let end = Instant::now() + Duration::from_secs(2);
        let mut accepted = false;
        while Instant::now() < end {
            let plain = screen(self.session, self.pane).await.unwrap_or_default();
            if !accepted && cache_notice(&plain, change.effort.as_deref()) {
                self.keys("Enter").await;
                accepted = true;
            } else if empty_box(&plain, &self.styled().await) {
                return Ok(());
            }
            pause(40).await;
        }
        Err(refuse(
            "Claude didn't confirm the settings; check its terminal",
        ))
    }

    async fn styled(&self) -> String {
        let args = ["capture-pane", "-p", "-e", "-t", self.pane];
        tmux(self.session, &args, None).await.unwrap_or_default()
    }

    /// Opens the picker: only into an empty box, never over a draft or another menu.
    async fn open(&self) -> Result<Picker, Refusal> {
        let plain = screen(self.session, self.pane).await.unwrap_or_default();
        if !empty_box(&plain, &self.styled().await) {
            return Err(refuse(
                "finish the terminal's draft or close its menu first",
            ));
        }
        paste(self.session, self.pane, "/model").await;
        pause(100).await;
        self.keys("Enter").await;
        self.wait(None, Duration::from_millis(1500)).await
    }

    /// The settings, after switching to `change` when given; the picker is closed after.
    pub async fn settings(&self, change: Option<&ModelChange>) -> Result<ModelSettings, Refusal> {
        let now = self.open().await?;
        let got = self.read(now, change).await;
        if self.shown().await.is_some() {
            self.keys("Escape").await;
        }
        got
    }

    async fn read(
        &self,
        now: Picker,
        change: Option<&ModelChange>,
    ) -> Result<ModelSettings, Refusal> {
        let (model, effort) = (now.selected.clone(), now.effort.clone());
        let (models, now) = self.catalog(now, effort.as_deref()).await?;
        let Some(change) = change else {
            return Ok(ModelSettings {
                model,
                effort,
                models,
            });
        };
        self.apply(now, change, &models).await?;
        let confirmed = self.open().await?;
        let (model, effort) = (confirmed.selected, confirmed.effort);
        if (&model, &effort) != (&change.model, &change.effort) {
            return Err(refuse(
                "Claude didn't confirm these settings; check its terminal",
            ));
        }
        Ok(ModelSettings {
            model,
            effort,
            models,
        })
    }
}

/// Claude's notice that a new effort re-reads the cached conversation, for exactly `effort`,
/// its Yes focused.
fn cache_notice(screen: &str, effort: Option<&str>) -> bool {
    let Some(at) = screen.rfind("Change effort level?") else {
        return false;
    };
    let want = match effort {
        Some("ultracode") => "xhigh",
        Some(e) => e,
        None => return false,
    };
    let body = screen[at..]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    body.contains(&format!("❯ 1. Yes, switch to {want}"))
}

/// A short wait while Claude redraws its pane after a key (tmux has no event for a redraw;
/// only while a request drives the picker, never idle).
async fn pause(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}
