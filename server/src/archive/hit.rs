//! Archive search's words: a message's text as the index keeps it (the user's or a reply's words,
//! not a tool's), and the hit: the first message holding every searched word, cut to a line
//! around the first of them.

use serde_json::Value;

/// Characters kept before the first word.
const BEFORE: usize = 40;
/// The excerpt's length at most.
const LINE: usize = 160;

/// One message's words, flattened to one line, and in lower case for finding.
pub struct Said {
    flat: String,
    low: String,
}

impl Said {
    /// A message's words: its text, or its text blocks joined; `None` for no words or Claude
    /// Code's own tags.
    pub fn of(content: &Value) -> Option<Said> {
        let text = match content {
            Value::String(s) => s.clone(),
            Value::Array(blocks) => {
                let text = blocks.iter().filter(|b| b["type"] == "text");
                let text = text.filter_map(|b| b["text"].as_str());
                text.collect::<Vec<_>>().join(" ")
            }
            _ => String::new(),
        };
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if flat.is_empty() || crate::agents::transcript::tagged(&flat) {
            return None;
        }
        let low = flat.to_lowercase();
        Some(Said { flat, low })
    }

    /// Whether it holds every one of `words` (lower case).
    pub fn holds(&self, words: &[String]) -> bool {
        words.iter().all(|w| self.low.contains(w.as_str()))
    }

    /// Cut around the first of `words`.
    pub fn excerpt(&self, words: &[String]) -> String {
        let chars: Vec<char> = self.flat.chars().collect();
        let at = words.first().and_then(|w| self.low.find(w.as_str()));
        // (lower case can change a character's length: count characters in what came before)
        let at = at.map_or(0, |at| self.low[..at].chars().count().min(chars.len()));
        let from = at.saturating_sub(BEFORE);
        let to = (from + LINE).min(chars.len());
        let mut out: String = chars[from..to].iter().collect();
        if from > 0 {
            out = format!("…{}", out.trim_start());
        }
        if to < chars.len() {
            out = format!("{}…", out.trim_end());
        }
        out
    }
}

/// The searched words, in lower case.
pub fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// The excerpt of the first of `said` holding every one of `words`.
pub fn hit(said: &[Said], words: &[String]) -> Option<String> {
    let first = said.iter().find(|s| s.holds(words))?;
    Some(first.excerpt(words))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(contents: &[Value]) -> Vec<Said> {
        contents.iter().filter_map(Said::of).collect()
    }

    #[test]
    fn the_first_message_holding_every_word_is_cut_around_the_first() {
        let long = format!(
            "{} the Picker sheet flickers when grep runs {}",
            "a ".repeat(40),
            "b ".repeat(80)
        );
        let all = said(&[
            json!("nothing here"),
            json!([{"type": "tool_result", "content": "picker grep in a tool"}]),
            json!("<command-name>picker grep</command-name>"),
            json!(long),
            json!("picker grep again"),
        ]);
        assert_eq!(all.len(), 3);
        let got = hit(&all, &words("grep picker")).unwrap();
        assert!(got.starts_with("…a a"), "{got}");
        assert!(got.contains("the Picker sheet flickers when grep runs"));
        assert!(got.ends_with('…') && got.chars().count() <= 162, "{got}");
        assert_eq!(hit(&all, &words("missing")), None);
        assert_eq!(
            hit(&said(&[json!("short Grep")]), &words("grep")).as_deref(),
            Some("short Grep")
        );
    }
}
