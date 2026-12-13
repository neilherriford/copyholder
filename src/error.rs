//! Errors and warnings reported to the user (constitution Principle II).
//!
//! Every error says what happened (`Display`) and what to do about it (`help`).

use std::fmt;
use std::path::PathBuf;

/// A failure that stops a render.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("{} has nothing to render", path.display())]
    EmptyDocument { path: PathBuf },

    #[error("{}:{line}: invalid front matter: {message}", path.display())]
    FrontMatter {
        path: PathBuf,
        line: usize,
        message: String,
    },

    #[error("{}:1: front matter starts with `---`", path.display())]
    YamlFrontMatter { path: PathBuf },

    #[error("{}:{line}: unsupported markdown: {element}", path.display())]
    Unsupported {
        path: PathBuf,
        line: usize,
        element: String,
    },

    #[error("{}:{line}: table has {count} column{}", path.display(), plural(*count))]
    TableColumns {
        path: PathBuf,
        line: usize,
        count: usize,
    },

    #[error("cannot tell what type of document {} is", path.display())]
    UnknownType {
        path: PathBuf,
        available: Vec<String>,
    },

    #[error("no template for style `{style}`")]
    UnknownStyle {
        style: String,
        available: Vec<String>,
    },

    #[error("cannot read template {}: {source}", path.display())]
    TemplateRead {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("template `{template}` is invalid: {message}")]
    TemplateInvalid { template: String, message: String },

    #[error("template `{template}` uses `{{{field}}}`, but the front matter has no `{field}`")]
    MissingField { template: String, field: String },

    #[error("template `{template}`: header slots overlap in {place}")]
    SlotOverlap { template: String, place: String },

    #[error("{}: the font cannot show {ch:?} (U+{code:04X}){}", path.display(), line_suffix(*line))]
    MissingGlyph {
        path: PathBuf,
        line: Option<usize>,
        ch: char,
        code: u32,
    },

    #[error("{} is over the page limit by {lines} line{}", path.display(), plural(*lines))]
    OverLimit {
        path: PathBuf,
        lines: usize,
        limit: usize,
    },

    #[error("cannot write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("could not produce the PDF: {message}")]
    Pdf { message: String },

    #[error("{arg} `{value}` has no letters or digits to make a folder name from")]
    EmptyName { arg: &'static str, value: String },

    #[error("{arg} `{value}` would use the folder `{name}/`, which is reserved")]
    ReservedName {
        arg: &'static str,
        value: String,
        name: String,
    },

    #[error("there is no bank resume at {}", path.display())]
    MissingBank { path: PathBuf },

    #[error("cannot create {}: {source}", path.display())]
    Create {
        path: PathBuf,
        source: std::io::Error,
        /// Paths this run created before the failure; they are kept.
        created: Vec<PathBuf>,
    },
}

fn line_suffix(line: Option<usize>) -> String {
    line.map(|l| format!(" on line {l}")).unwrap_or_default()
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

impl Error {
    /// What the user can do to fix the problem.
    #[must_use]
    pub fn help(&self) -> String {
        match self {
            Self::Read { .. } => "check that the file exists and that you can read it".into(),
            Self::EmptyDocument { .. } => {
                "add some content after the front matter, then render again".into()
            }
            Self::FrontMatter { .. } => {
                "front matter is TOML between `+++` lines, e.g. `type = \"resume\"`; \
                 every key other than `type`, `style` and `keywords` must be a string"
                    .into()
            }
            Self::YamlFrontMatter { .. } => {
                "copyholder front matter is TOML between `+++` lines, e.g.\n  \
                 +++\n  type = \"resume\"\n  name = \"Foo Bar\"\n  +++"
                    .into()
            }
            Self::Unsupported { .. } => {
                "supported markdown is: headings (#, ##, ###), single-level `-` bullets, \
                 two-column tables, paragraphs, **bold**, *italic* and [links](url); \
                 remove or rewrite this element"
                    .into()
            }
            Self::TableColumns { .. } => {
                "tables must have exactly two columns; split or merge the columns".into()
            }
            Self::UnknownType { available, .. } => format!(
                "add `type = \"<type>\"` to the front matter, or name the file after a type \
                 (e.g. resume-acme.md); available types: {}",
                available.join(", ")
            ),
            Self::UnknownStyle { available, .. } => format!(
                "set `style` to one of: {}; or add `.copyholder/templates/<style>.toml`",
                available.join(", ")
            ),
            Self::TemplateRead { .. } => {
                "check that the template file exists and that you can read it".into()
            }
            Self::TemplateInvalid { .. } => {
                "fix the template; its format is described in the copyholder README".into()
            }
            Self::MissingField { field, .. } => {
                format!("add `{field} = \"...\"` to the document's front matter")
            }
            Self::SlotOverlap { .. } => {
                "shorten the front matter values shown in that row, or change the template".into()
            }
            Self::MissingGlyph { .. } => {
                "replace the character, or use a template style whose font has it".into()
            }
            Self::OverLimit { limit, .. } => format!(
                "trim the content to fit {limit} page{}; the previous PDF was left unchanged",
                plural(*limit)
            ),
            Self::Write { .. } => {
                "check that the folder exists and is writable; the previous PDF, if any, \
                 was left unchanged"
                    .into()
            }
            Self::Pdf { .. } => "this is a bug in copyholder; please report it".into(),
            Self::EmptyName { arg, .. } => format!("give a {arg} name with at least one letter or digit"),
            Self::ReservedName { arg, name, .. } => {
                format!("`{name}/` holds the bank; spell the {arg} differently, e.g. `{name}-co`")
            }
            Self::MissingBank { .. } => {
                "run `copyholder init` to create the bank, then write your resume in \
                 bank/resume.markdown"
                    .into()
            }
            Self::Create { .. } => {
                "check that you can write to that folder, then run the command again; it only \
                 adds what is missing"
                    .into()
            }
        }
    }
}

/// A problem that does not stop a render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    Spelling { line: usize, word: String },
    SectionSplit { line: usize },
    UnusedField { name: String },
}

impl Warning {
    /// The source line the warning is about, if any.
    #[must_use]
    pub fn line(&self) -> Option<usize> {
        match self {
            Self::Spelling { line, .. } | Self::SectionSplit { line } => Some(*line),
            Self::UnusedField { .. } => None,
        }
    }

    /// What the user can do about the warning.
    #[must_use]
    pub fn help(&self) -> &'static str {
        match self {
            Self::Spelling { .. } => {
                "fix the spelling, or add the word to .copyholder/dictionary.txt"
            }
            Self::SectionSplit { .. } => "shorten the section if you want it on one page",
            Self::UnusedField { .. } => {
                "check the spelling of the field name, or remove it from the front matter"
            }
        }
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spelling { word, .. } => write!(f, "unknown word \"{word}\""),
            Self::SectionSplit { .. } => write!(f, "section is longer than a page and was split"),
            Self::UnusedField { name } => {
                write!(f, "front matter field `{name}` is not used by the template")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_limit_message_counts_lines_and_pages() {
        let e = Error::OverLimit {
            path: "r.md".into(),
            lines: 1,
            limit: 2,
        };
        assert_eq!(e.to_string(), "r.md is over the page limit by 1 line");
        assert!(e.help().contains("fit 2 pages"));
        let e = Error::OverLimit {
            path: "r.md".into(),
            lines: 3,
            limit: 1,
        };
        assert!(e.to_string().ends_with("3 lines"));
        assert!(e.help().contains("fit 1 page;"));
    }

    #[test]
    fn workspace_errors_say_what_and_how() {
        let e = Error::EmptyName { arg: "company", value: "!!!".into() };
        assert_eq!(e.to_string(), "company `!!!` has no letters or digits to make a folder name from");
        assert!(e.help().contains("company name"));
        let e = Error::ReservedName { arg: "company", value: "Bank".into(), name: "bank".into() };
        assert!(e.to_string().contains("`bank/`"));
        assert!(e.help().contains("bank-co"));
        let e = Error::MissingBank { path: "bank/resume.markdown".into() };
        assert!(e.to_string().contains("bank/resume.markdown"));
        assert!(e.help().contains("copyholder init"));
        let e = Error::Create {
            path: "acme".into(),
            source: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
            created: Vec::new(),
        };
        assert!(e.to_string().starts_with("cannot create acme"));
        assert!(e.help().contains("only adds what is missing"));
    }

    #[test]
    fn missing_field_message_names_field_and_fix() {
        let e = Error::MissingField {
            template: "farmer-resume".into(),
            field: "email".into(),
        };
        assert!(e.to_string().contains("`{email}`"));
        assert!(e.help().contains("email = "));
    }

    #[test]
    fn missing_glyph_mentions_line_when_known() {
        let e = Error::MissingGlyph {
            path: "a.md".into(),
            line: Some(4),
            ch: '★',
            code: 0x2605,
        };
        assert!(e.to_string().ends_with("on line 4"));
        let e = Error::MissingGlyph {
            path: "a.md".into(),
            line: None,
            ch: '★',
            code: 0x2605,
        };
        assert!(e.to_string().ends_with("(U+2605)"));
    }

    #[test]
    fn every_error_has_help() {
        let p = PathBuf::from("x.md");
        let io = || std::io::Error::other("boom");
        let all = vec![
            Error::Read { path: p.clone(), source: io() },
            Error::EmptyDocument { path: p.clone() },
            Error::FrontMatter { path: p.clone(), line: 2, message: "m".into() },
            Error::YamlFrontMatter { path: p.clone() },
            Error::Unsupported { path: p.clone(), line: 3, element: "code block".into() },
            Error::TableColumns { path: p.clone(), line: 3, count: 3 },
            Error::UnknownType { path: p.clone(), available: vec!["resume".into()] },
            Error::UnknownStyle { style: "s".into(), available: vec!["notes".into()] },
            Error::TemplateRead { path: p.clone(), source: io() },
            Error::TemplateInvalid { template: "t".into(), message: "m".into() },
            Error::SlotOverlap { template: "t".into(), place: "row 2".into() },
            Error::Write { path: p, source: io() },
            Error::Pdf { message: "m".into() },
        ];
        for e in all {
            assert!(!e.to_string().is_empty());
            assert!(!e.help().is_empty(), "{e}");
        }
    }

    #[test]
    fn warnings_display_and_help() {
        let w = Warning::Spelling { line: 3, word: "teh".into() };
        assert_eq!(w.to_string(), "unknown word \"teh\"");
        assert_eq!(w.line(), Some(3));
        assert_eq!(Warning::UnusedField { name: "x".into() }.line(), None);
        assert!(w.help().contains("dictionary.txt"));
        assert!(Warning::SectionSplit { line: 9 }.to_string().contains("split"));
        assert!(Warning::UnusedField { name: "titel".into() }.to_string().contains("titel"));
        assert!(!Warning::SectionSplit { line: 1 }.help().is_empty());
        assert!(!Warning::UnusedField { name: "x".into() }.help().is_empty());
    }
}
