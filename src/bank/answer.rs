//! The model's answer for `bank` (specs/005-bank-backport contracts/model-answer.md).

use serde::Deserialize;
use serde_json::{Value, json};

use crate::review::answer::strip_fence;

/// A bank file a change may target (data-model.md `BankFile`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BankFile {
    Bullets,
    Profiles,
    LetterParagraphs,
    EmailTemplates,
    WorkHistory,
}

impl BankFile {
    pub const ALL: [BankFile; 5] =
        [Self::Bullets, Self::Profiles, Self::LetterParagraphs, Self::EmailTemplates, Self::WorkHistory];

    /// The file's name in `bank/`.
    #[must_use]
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Bullets => "bullets.markdown",
            Self::Profiles => "profiles.markdown",
            Self::LetterParagraphs => "letter-paragraphs.markdown",
            Self::EmailTemplates => "email-templates.markdown",
            Self::WorkHistory => "work-history.markdown",
        }
    }

    /// The `#` title of a new file.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Bullets => "Bullets",
            Self::Profiles => "Profiles",
            Self::LetterParagraphs => "Letter Paragraphs",
            Self::EmailTemplates => "Email Templates",
            Self::WorkHistory => "Work History",
        }
    }

    /// The JSON name the model uses.
    fn json_name(self) -> &'static str {
        match self {
            Self::Bullets => "bullets",
            Self::Profiles => "profiles",
            Self::LetterParagraphs => "letter_paragraphs",
            Self::EmailTemplates => "email_templates",
            Self::WorkHistory => "work_history",
        }
    }
}

/// New item or a rewrite of an existing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    New,
    Rewrite,
}

/// One suggested bank change (data-model.md `BankChange`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BankChange {
    pub file: BankFile,
    pub heading: String,
    pub kind: Kind,
    pub replaces: String,
    pub line: String,
    pub candidate: usize,
    pub quote: String,
    pub reason: String,
}

/// The whole answer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub observations: Vec<String>,
    pub changes: Vec<BankChange>,
}

/// The JSON schema both providers are made to follow.
#[must_use]
pub fn schema() -> Value {
    let text = json!({ "type": "string" });
    let files: Vec<&str> = BankFile::ALL.iter().map(|f| f.json_name()).collect();
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["observations", "changes"],
        "properties": {
            "observations": { "type": "array", "items": text },
            "changes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["file", "heading", "kind", "replaces", "line", "candidate", "quote", "reason"],
                    "properties": {
                        "file": { "type": "string", "enum": files },
                        "heading": text,
                        "kind": { "type": "string", "enum": ["new", "rewrite"] },
                        "replaces": text,
                        "line": text,
                        "candidate": { "type": "integer" },
                        "quote": text,
                        "reason": text
                    }
                }
            }
        }
    })
}

/// Parses an answer. Tolerates a markdown code fence around the JSON. A multi-line `line` is
/// accepted here and dropped by the checks.
///
/// # Errors
/// A description of what's wrong, for [`crate::error::Error::BadAnswer`].
pub fn parse(text: &str) -> Result<Answer, String> {
    serde_json::from_str(strip_fence(text)).map_err(|e| format!("not the expected JSON: {e}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One change as JSON.
    pub(crate) fn change_json(file: &str, heading: &str, kind: &str, replaces: &str, line: &str, candidate: usize, quote: &str) -> Value {
        json!({ "file": file, "heading": heading, "kind": kind, "replaces": replaces, "line": line,
                "candidate": candidate, "quote": quote, "reason": "r" })
    }

    /// A whole answer as text.
    pub(crate) fn answer_json(changes: &[Value]) -> String {
        json!({ "observations": ["o"], "changes": changes }).to_string()
    }

    #[test]
    fn parses_a_good_answer_in_a_fence() {
        let text = format!("```json\n{}\n```", answer_json(&[change_json("letter_paragraphs", "", "new", "", "- x", 3, "x")]));
        let a = parse(&text).unwrap();
        assert_eq!(a.observations, ["o"]);
        let c = &a.changes[0];
        assert_eq!((c.file, c.kind, c.candidate), (BankFile::LetterParagraphs, Kind::New, 3));
        assert_eq!(c.file.file_name(), "letter-paragraphs.markdown");
    }

    #[test]
    fn rejects_missing_fields_and_unknown_files() {
        for field in ["file", "heading", "kind", "replaces", "line", "candidate", "quote", "reason"] {
            let mut c = change_json("bullets", "", "new", "", "- x", 1, "x");
            c.as_object_mut().unwrap().remove(field);
            assert!(parse(&answer_json(&[c])).is_err(), "{field}");
        }
        assert!(parse(&answer_json(&[change_json("resume", "", "new", "", "- x", 1, "x")])).is_err());
        assert!(parse(&answer_json(&[change_json("bullets", "", "maybe", "", "- x", 1, "x")])).is_err());
        assert!(parse("not json").unwrap_err().starts_with("not the expected JSON"));
    }

    #[test]
    fn a_multi_line_line_parses_for_the_checks_to_drop() {
        let a = parse(&answer_json(&[change_json("bullets", "", "new", "", "- a\n- b", 1, "x")])).unwrap();
        assert_eq!(a.changes[0].line, "- a\n- b");
    }

    #[test]
    fn the_schema_lists_every_file_and_field() {
        let s = schema();
        let item = &s["properties"]["changes"]["items"];
        assert_eq!(item["properties"]["file"]["enum"].as_array().unwrap().len(), 5);
        assert_eq!(item["required"].as_array().unwrap().len(), 8);
        let titles: Vec<&str> = BankFile::ALL.iter().map(|f| f.title()).collect();
        assert_eq!(titles, ["Bullets", "Profiles", "Letter Paragraphs", "Email Templates", "Work History"]);
    }
}
