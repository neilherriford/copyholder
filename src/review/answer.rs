//! The model's answer (contracts/model-answer.md; data-model.md `Answer` and `Change`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::sources::SourceKind;

/// data-model.md `Answer`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Answer {
    pub observations: Vec<String>,
    pub actions: Vec<String>,
    pub changes: Vec<Change>,
}

/// data-model.md `Change`. `source_kind` is `None` for a change that names no source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub find: String,
    pub replace: String,
    pub reason: String,
    pub source_kind: Option<SourceKind>,
    pub source_file: String,
    pub quote: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAnswer {
    observations: Vec<String>,
    actions: Vec<String>,
    changes: Vec<RawChange>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawChange {
    find: String,
    replace: String,
    reason: String,
    source: RawSource,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSource {
    kind: RawKind,
    file: String,
    quote: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawKind {
    Kind(SourceKind),
    None(NoneKind),
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum NoneKind {
    None,
}

/// The JSON schema both providers are made to follow.
#[must_use]
pub fn schema() -> Value {
    let strings = json!({ "type": "array", "items": { "type": "string" } });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["observations", "actions", "changes"],
        "properties": {
            "observations": strings,
            "actions": strings,
            "changes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["find", "replace", "reason", "source"],
                    "properties": {
                        "find": { "type": "string" },
                        "replace": { "type": "string" },
                        "reason": { "type": "string" },
                        "source": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["kind", "file", "quote"],
                            "properties": {
                                "kind": {
                                    "type": "string",
                                    "enum": ["bank", "work_history", "job", "notes", "document", "none"]
                                },
                                "file": { "type": "string" },
                                "quote": { "type": "string" }
                            }
                        }
                    }
                }
            }
        }
    })
}

/// `text` without a markdown code fence around it, if it has one.
pub(crate) fn strip_fence(text: &str) -> &str {
    let t = text.trim();
    t.strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .and_then(|r| r.trim_end().strip_suffix("```"))
        .unwrap_or(t)
        .trim()
}

/// Parses an answer. Tolerates a markdown code fence around the JSON.
///
/// # Errors
/// A description of what's wrong, for [`crate::error::Error::BadAnswer`].
pub fn parse(text: &str) -> Result<Answer, String> {
    let raw: RawAnswer = serde_json::from_str(strip_fence(text)).map_err(|e| format!("not the expected JSON: {e}"))?;
    Ok(Answer {
        observations: raw.observations,
        actions: raw.actions,
        changes: raw
            .changes
            .into_iter()
            .map(|c| Change {
                find: c.find,
                replace: c.replace,
                reason: c.reason,
                source_kind: match c.source.kind {
                    RawKind::Kind(k) => Some(k),
                    RawKind::None(NoneKind::None) => None,
                },
                source_file: c.source.file,
                quote: c.source.quote,
            })
            .collect(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A change in the answer's JSON form, for tests.
    pub(crate) fn change_json(find: &str, replace: &str, kind: &str, file: &str, quote: &str) -> Value {
        json!({ "find": find, "replace": replace, "reason": "r", "source": { "kind": kind, "file": file, "quote": quote } })
    }

    pub(crate) fn answer_json(changes: &[Value]) -> String {
        json!({ "observations": ["o"], "actions": ["a"], "changes": changes }).to_string()
    }

    #[test]
    fn parses_every_kind_including_none() {
        let text = answer_json(&[
            change_json("a\n", "b\n", "bank", "bullets.markdown", "b"),
            change_json("c\n", "d\n", "none", "", ""),
            change_json("e\n", "f\n", "work_history", "work-history.markdown", "f"),
        ]);
        let a = parse(&text).unwrap();
        assert_eq!(a.observations, ["o"]);
        assert_eq!(a.actions, ["a"]);
        assert_eq!(a.changes[0].source_kind, Some(SourceKind::Bank));
        assert_eq!(a.changes[0].source_file, "bullets.markdown");
        assert_eq!(a.changes[1].source_kind, None);
        assert_eq!(a.changes[2].source_kind, Some(SourceKind::WorkHistory));
        assert_eq!((a.changes[0].find.as_str(), a.changes[0].replace.as_str()), ("a\n", "b\n"));
        assert_eq!(a.changes[0].reason, "r");
        assert_eq!(a.changes[0].quote, "b");
    }

    #[test]
    fn a_code_fence_is_tolerated() {
        let text = format!("```json\n{}\n```\n", answer_json(&[]));
        assert!(parse(&text).unwrap().changes.is_empty());
        assert!(parse(&format!("```\n{}\n```", answer_json(&[]))).is_ok());
    }

    #[test]
    fn malformed_answers_are_errors() {
        for bad in [
            "",
            "{",
            r#"{"observations":[],"actions":[]}"#,
            r#"{"observations":[],"actions":[],"changes":[],"extra":1}"#,
            &answer_json(&[change_json("a", "b", "resume", "", "")]),
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn schema_requires_every_field() {
        let s = schema();
        assert_eq!(s["required"], json!(["observations", "actions", "changes"]));
        let change = &s["properties"]["changes"]["items"];
        assert_eq!(change["additionalProperties"], json!(false));
        assert_eq!(change["properties"]["source"]["required"], json!(["kind", "file", "quote"]));
    }
}
