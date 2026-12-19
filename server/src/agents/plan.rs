//! The plan a TodoWrite call sets (its `todos`: content and status), or Codex's `update_plan`
//! (its `plan`: step and status), as `proto` plan items.

use serde_json::Value;
use valerie_proto::agents::{PlanItem, PlanState};

/// The items of a TodoWrite call's input, in order; empty for any other input.
pub fn of(input: &Value) -> Vec<PlanItem> {
    let todos = input["todos"]
        .as_array()
        .or(input["plan"].as_array())
        .map(Vec::as_slice)
        .unwrap_or_default();
    todos
        .iter()
        .filter_map(|t| {
            let state = match t["status"].as_str()? {
                "completed" => PlanState::Done,
                "in_progress" => PlanState::Active,
                _ => PlanState::Pending,
            };
            let text = t["content"]
                .as_str()
                .or(t["step"].as_str())?
                .trim()
                .to_owned();
            (!text.is_empty()).then_some(PlanItem { state, text })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todos_become_plan_items() {
        let input = serde_json::json!({"todos": [
            {"content": "Read the spring", "status": "completed", "activeForm": "Reading"},
            {"content": "Damp it", "status": "in_progress"},
            {"content": "Test", "status": "pending"},
            {"content": "  ", "status": "pending"},
            {"status": "pending"},
        ]});
        let states: Vec<_> = of(&input).into_iter().map(|i| (i.state, i.text)).collect();
        assert_eq!(
            states,
            [
                (PlanState::Done, "Read the spring".to_owned()),
                (PlanState::Active, "Damp it".to_owned()),
                (PlanState::Pending, "Test".to_owned()),
            ]
        );
        assert!(of(&serde_json::json!({"command": "ls"})).is_empty());
        let codex = serde_json::json!({"plan": [{"step": "Read", "status": "in_progress"}]});
        assert_eq!(
            of(&codex)[0],
            PlanItem {
                state: PlanState::Active,
                text: "Read".into()
            }
        );
    }
}
