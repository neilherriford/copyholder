//! The model's answer for `fit`: observations and find-and-replace changes, with no sources
//! (specs/006-fit-page-limit contracts/cli.md).

use serde::Deserialize;
use serde_json::{Value, json};

use crate::review::answer::strip_fence;

/// One suggested cut.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub find: String,
    pub replace: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub observations: Vec<String>,
    pub changes: Vec<Change>,
}

/// The JSON schema both providers are made to follow.
#[must_use]
pub fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["observations", "changes"],
        "properties": {
            "observations": { "type": "array", "items": { "type": "string" } },
            "changes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["find", "replace", "reason"],
                    "properties": {
                        "find": { "type": "string" },
                        "replace": { "type": "string" },
                        "reason": { "type": "string" }
                    }
                }
            }
        }
    })
}

/// Parses an answer. Tolerates a markdown code fence around the JSON.
///
/// # Errors
/// A description of what's wrong, for [`crate::error::Error::BadAnswer`].
pub fn parse(text: &str) -> Result<Answer, String> {
    serde_json::from_str(strip_fence(text)).map_err(|e| format!("not the expected JSON: {e}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn answer_json(changes: &[(&str, &str)]) -> String {
        let changes: Vec<Value> = changes.iter().map(|(f, r)| json!({ "find": f, "replace": r, "reason": "shorter" })).collect();
        json!({ "observations": ["long phrasing"], "changes": changes }).to_string()
    }

    #[test]
    fn parses_a_good_answer_with_or_without_a_fence() {
        let a = parse(&answer_json(&[("- a b c\n", "- a b\n")])).unwrap();
        assert_eq!(a.observations, ["long phrasing"]);
        assert_eq!(a.changes, [Change { find: "- a b c\n".into(), replace: "- a b\n".into(), reason: "shorter".into() }]);
        assert!(parse(&format!("```json\n{}\n```", answer_json(&[]))).unwrap().changes.is_empty());
    }

    #[test]
    fn malformed_or_truncated_answers_are_errors() {
        for bad in [
            "",
            r#"{"observations":[],"changes":[{"find":"a","replace":"b"}]}"#,
            r#"{"observations":[],"changes":[{"find":"a","reason":"r"}]}"#,
            r#"{"observations":[],"changes":[{"replace":"b","reason":"r"}]}"#,
            r#"{"changes":[]}"#,
            r#"{"observations":[]}"#,
            r#"{"observations":[],"changes":[],"extra":1}"#,
            r#"{"observations":["a"],"changes":[{"find":"a","repl"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn schema_requires_every_field() {
        let s = schema();
        assert_eq!(s["required"], json!(["observations", "changes"]));
        assert_eq!(s["properties"]["changes"]["items"]["required"], json!(["find", "replace", "reason"]));
    }
}
