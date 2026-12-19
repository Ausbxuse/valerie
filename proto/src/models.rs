//! An agent's model and effort as its own `/model` picker lists them (this session only):
//! what `GET` reads and what `POST` asks it to switch to (`routes::model`).

use serde::{Deserialize, Serialize};

/// One row of the picker and the effort levels its slider offers, lowest first.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct ModelChoice {
    pub id: String,
    pub label: String,
    /// The picker's own words for the row ("Most capable").
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub efforts: Vec<String>,
    #[serde(default)]
    pub default_effort: Option<String>,
}

/// The session's model and effort now, and every model it could switch to.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct ModelSettings {
    pub model: String,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub models: Vec<ModelChoice>,
}

impl ModelSettings {
    pub fn current(&self) -> Option<&ModelChoice> {
        self.models.iter().find(|m| m.id == self.model)
    }
}

/// `POST` body: the model (a `ModelChoice::id`) and effort to use from the next request on.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct ModelChange {
    pub model: String,
    #[serde(default)]
    pub effort: Option<String>,
}

/// The effort as the picker words it ("xhigh" is "Extra high").
pub fn effort_label(effort: &str) -> String {
    match effort {
        "xhigh" => "Extra high".into(),
        "max" => "Max".into(),
        "ultracode" => "Ultracode".into(),
        e => {
            let mut c = e.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        }
    }
}

/// The pill's words: the model's name without its parenthesis, then the effort.
pub fn pill_label(model: &str, effort: Option<&str>) -> String {
    let m = model.split(" (").next().unwrap_or(model).trim();
    match effort {
        Some(e) if !e.is_empty() => format!("{m} · {}", effort_label(e)),
        _ => m.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pill_names_model_and_effort() {
        assert_eq!(
            pill_label("Opus 4.5 (1M context)", Some("high")),
            "Opus 4.5 · High"
        );
        assert_eq!(pill_label("gpt-5.5", Some("xhigh")), "gpt-5.5 · Extra high");
        assert_eq!(pill_label("opus", None), "opus");
    }
}
