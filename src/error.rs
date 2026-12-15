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

    #[error("{} is still over the page limit by {lines} line{} after fitting", path.display(), plural(*lines))]
    StillOver { path: PathBuf, lines: usize, patched: bool },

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

    #[error("no review config found (looked for {})", list_paths(searched))]
    NoConfig { searched: Vec<PathBuf> },

    #[error("{}: invalid review config: {message}", path.display())]
    Config { path: PathBuf, message: String },

    #[error("{}: an API key is written in the config", path.display())]
    KeyInConfig { path: PathBuf },

    #[error("the environment variable `{var}` is not set")]
    KeyMissing { var: String },

    #[error("there is no bank in {}", root.display())]
    NoBank { root: PathBuf },

    #[error("{} is missing or empty", path.display())]
    MissingJob { path: PathBuf },

    #[error("{}", if *declined { "consent declined; nothing was sent" } else { "consent is needed and there is no terminal to ask on; nothing was sent" })]
    NoConsent { declined: bool },

    #[error("the input is about {estimate} tokens, over the {limit}-token limit; nothing was sent")]
    TooLarge { estimate: usize, limit: usize },

    #[error("`context = {context}` is larger than {model}'s context of {model_max} tokens")]
    ContextTooBig { model: String, context: usize, model_max: usize },

    #[error("{model} read only {read} of the input tokens before its {context}-token limit; the answer was discarded")]
    InputCutOff { model: String, read: usize, context: usize },

    #[error("cannot reach {provider}: {message}")]
    Network { provider: String, message: String },

    #[error("{provider} is rate limiting requests and still was after {attempts} attempts")]
    RateLimited { provider: String, attempts: usize },

    #[error("{provider} returned an error (HTTP {status}): {message}")]
    Provider { provider: String, status: u16, message: String },

    #[error("{provider} declined to answer ({category})")]
    Refused { provider: String, category: String },

    #[error("the model's answer was unusable twice: {message}")]
    BadAnswer { message: String },

    #[error("the patch for {} doesn't apply cleanly: {message}", path.display())]
    PatchCheck { path: PathBuf, message: String },

    // view and apply (specs/004-view-apply contracts/cli.md "Errors")
    #[error("can't read {path}: {source}")]
    PatchRead { path: String, source: std::io::Error },

    #[error("{path} isn't a patch: {reason}")]
    NotAPatch { path: String, reason: String },

    #[error("{file}: reversing a copy isn't supported")]
    ReverseCopy { file: String },

    #[error("{file}: binary patches aren't supported")]
    BinaryPatch { file: String },

    #[error("{file}: unsafe path in patch")]
    UnsafePath { file: String },

    #[error("{file}: change at line {line} doesn't match the file")]
    HunkFailed { file: String, line: usize, already_applied: bool },

    #[error("{file}: no such file")]
    NoSuchFile { file: String },

    #[error("{file}: already exists")]
    AlreadyExists { file: String },

    #[error("can't write {file}: {source}{}", replaced_suffix(replaced))]
    PatchWrite { file: String, source: std::io::Error, replaced: Vec<String> },

    #[error("-i needs a terminal")]
    NeedsTerminal,

    #[error("-i can't read the patch from stdin")]
    InteractiveStdin,

    /// Every failure of one `apply`, in patch order; never empty.
    #[error("{}", failures.iter().map(ToString::to_string).collect::<Vec<_>>().join("\nerror: "))]
    Apply { failures: Vec<Error> },
}

fn replaced_suffix(replaced: &[String]) -> String {
    if replaced.is_empty() { String::new() } else { format!(" (already replaced: {})", replaced.join(", ")) }
}

fn list_paths(paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return "no config folders".into();
    }
    paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
}

/// The example config shown when there is none (contracts/cli.md "Config").
pub const EXAMPLE_CONFIG: &str = "[review]\n  \
     provider = \"ollama\"            # or \"anthropic\"\n  \
     model = \"qwen3.8:27b-mlx\"\n  \
     # for anthropic: model = \"claude-opus-5-5\" and api_key_env = \"ANTHROPIC_API_KEY\"";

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
            Self::StillOver { patched: true, .. } => {
                "apply the patch, then cut by hand or run fit again; the patch keeps the cuts that helped".into()
            }
            Self::StillOver { patched: false, .. } => "cut by hand, or run fit again for other suggestions".into(),
            Self::OverLimit { limit, .. } => format!(
                "trim the content to fit {limit} page{}, or run `copyholder fit` for suggested cuts; the previous PDF was left unchanged",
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
            Self::NoConfig { .. } | Self::Config { .. } | Self::KeyInConfig { .. } | Self::KeyMissing { .. } | Self::NoBank { .. } | Self::MissingJob { .. } | Self::NoConsent { .. } | Self::TooLarge { .. } | Self::ContextTooBig { .. } | Self::InputCutOff { .. } | Self::Network { .. } | Self::RateLimited { .. } | Self::Provider { .. } | Self::Refused { .. } | Self::BadAnswer { .. } | Self::PatchCheck { .. } => self.review_help(),
            _ => self.patch_help(),
        }
    }
}

impl Error {
    /// Help for the review errors (specs/003-review-patch contracts/cli.md "Errors").
    fn review_help(&self) -> String {
        match self {
            Self::NoConfig { .. } => {
                format!("create .copyholder/config.toml in the workspace with, e.g.:\n  {EXAMPLE_CONFIG}")
            }
            Self::Config { .. } => format!("fix the config; an example:\n  {EXAMPLE_CONFIG}"),
            Self::KeyInConfig { .. } => {
                "remove the key from the file and name the environment variable that holds it \
                 instead, e.g. `api_key_env = \"ANTHROPIC_API_KEY\"`"
                    .into()
            }
            Self::KeyMissing { var } => format!("export {var}=<your key> in the shell that runs copyholder"),
            Self::NoBank { .. } => "run `copyholder init` in the workspace to create the bank".into(),
            Self::MissingJob { .. } => "paste the job description into that file, then review again".into(),
            Self::NoConsent { .. } => {
                "run again in a terminal and answer `y`, or pass `--yes` to agree to sending these \
                 files to this provider and model"
                    .into()
            }
            Self::TooLarge { .. } => {
                "shorten the bank or the document, or raise `context` (ollama) or `max_input` \
                 (anthropic) in the config"
                    .into()
            }
            Self::ContextTooBig { model_max, .. } => {
                format!("set `context` to {model_max} or less in the config")
            }
            Self::InputCutOff { .. } => {
                "raise `context` in the config, or shorten the bank or the document".into()
            }
            Self::Network { .. } => {
                "check the network connection, and for ollama that the server is running \
                 (`ollama serve`) at the configured `url`"
                    .into()
            }
            Self::RateLimited { .. } => "wait a minute and review again".into(),
            Self::Provider { status, .. } => match status {
                401 | 403 => "check that the API key in the named environment variable is valid".into(),
                404 => "check the `model` in the config; for ollama, run `ollama pull <model>`".into(),
                _ => "try again later; if it keeps happening, check the provider's status page".into(),
            },
            Self::Refused { .. } => "review again, or try a different model in the config".into(),
            Self::BadAnswer { .. } => {
                "review again; if it keeps happening, try a larger model or a lower temperature".into()
            }
            Self::PatchCheck { .. } => "this is a bug in copyholder; please report it".into(),
            _ => String::new(),
        }
    }
}

impl Error {
    /// Help for the view and apply errors (specs/004-view-apply contracts/cli.md "Errors").
    fn patch_help(&self) -> String {
        match self {
            Self::PatchRead { .. } => "check the path".into(),
            Self::NotAPatch { .. } => "pass a unified diff, e.g. from `review` or `git diff`".into(),
            Self::BinaryPatch { .. } => "apply it with git".into(),
            Self::ReverseCopy { .. } => "delete the copy instead".into(),
            Self::UnsafePath { .. } => "paths must be relative, without `..`".into(),
            Self::HunkFailed { already_applied: true, .. } => "it looks already applied; undo with -R".into(),
            Self::HunkFailed { .. } => "the file changed since the patch was made; re-run `review`".into(),
            Self::NoSuchFile { .. } => "check `-C` and `-p`".into(),
            Self::AlreadyExists { .. } => "move it aside".into(),
            Self::PatchWrite { replaced, .. } if replaced.is_empty() => {
                "check permissions and free space; no file was changed".into()
            }
            Self::PatchWrite { .. } => {
                "check permissions and free space; the files named were already replaced, so \
                 undo them with -R on those files"
                    .into()
            }
            Self::NeedsTerminal => "run it in a terminal, or apply the whole patch".into(),
            Self::InteractiveStdin => "pass the patch file's path".into(),
            Self::Apply { failures } => failures.first().map(Self::help).unwrap_or_default(),
            _ => String::new(),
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
        assert!(e.help().contains("fit 1 page,") && e.help().contains("run `copyholder fit`"));
    }

    #[test]
    fn still_over_says_how_many_lines_and_what_to_do() {
        let e = Error::StillOver { path: "qux/eng/resume.markdown".into(), lines: 2, patched: true };
        assert_eq!(e.to_string(), "qux/eng/resume.markdown is still over the page limit by 2 lines after fitting");
        assert!(e.help().contains("apply the patch"));
        let e = Error::StillOver { path: "r.md".into(), lines: 1, patched: false };
        assert!(e.to_string().contains("by 1 line after") && !e.help().contains("patch"));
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
            Error::Write { path: p.clone(), source: io() },
            Error::Pdf { message: "m".into() },
            Error::NoConfig { searched: vec![p.clone()] },
            Error::NoConfig { searched: vec![] },
            Error::Config { path: p.clone(), message: "m".into() },
            Error::KeyInConfig { path: p.clone() },
            Error::KeyMissing { var: "K".into() },
            Error::NoBank { root: p.clone() },
            Error::MissingJob { path: p.clone() },
            Error::NoConsent { declined: true },
            Error::NoConsent { declined: false },
            Error::TooLarge { estimate: 2, limit: 1 },
            Error::ContextTooBig { model: "m".into(), context: 2, model_max: 1 },
            Error::InputCutOff { model: "m".into(), read: 1, context: 2 },
            Error::Network { provider: "ollama".into(), message: "m".into() },
            Error::RateLimited { provider: "anthropic".into(), attempts: 4 },
            Error::Provider { provider: "a".into(), status: 401, message: "m".into() },
            Error::Provider { provider: "a".into(), status: 404, message: "m".into() },
            Error::Provider { provider: "a".into(), status: 500, message: "m".into() },
            Error::Refused { provider: "a".into(), category: "cyber".into() },
            Error::BadAnswer { message: "m".into() },
            Error::PatchCheck { path: p, message: "m".into() },
            Error::PatchRead { path: "p".into(), source: io() },
            Error::NotAPatch { path: "p".into(), reason: "r".into() },
            Error::ReverseCopy { file: "f".into() },
            Error::BinaryPatch { file: "f".into() },
            Error::UnsafePath { file: "/f".into() },
            Error::HunkFailed { file: "f".into(), line: 3, already_applied: true },
            Error::HunkFailed { file: "f".into(), line: 3, already_applied: false },
            Error::NoSuchFile { file: "f".into() },
            Error::AlreadyExists { file: "f".into() },
            Error::PatchWrite { file: "f".into(), source: io(), replaced: vec![] },
            Error::PatchWrite { file: "f".into(), source: io(), replaced: vec!["g".into()] },
            Error::NeedsTerminal,
            Error::InteractiveStdin,
            Error::Apply { failures: vec![Error::NoSuchFile { file: "f".into() }] },
        ];
        for e in all {
            assert!(!e.to_string().is_empty());
            assert!(!e.help().is_empty(), "{e}");
        }
    }

    #[test]
    fn review_errors_say_what_and_how() {
        let e = Error::NoConfig { searched: vec!["a/.copyholder/config.toml".into()] };
        assert!(e.to_string().contains("a/.copyholder/config.toml"));
        assert!(e.help().contains("[review]"), "the help shows an example config");
        assert!(Error::NoConsent { declined: false }.help().contains("--yes"));
        assert!(Error::NoConsent { declined: true }.to_string().contains("declined"));
        assert!(Error::KeyMissing { var: "ANTHROPIC_API_KEY".into() }.help().contains("export ANTHROPIC_API_KEY="));
        assert!(Error::TooLarge { estimate: 20, limit: 10 }.to_string().contains("20 tokens"));
    }

    #[test]
    fn apply_errors_list_every_failure_and_help_with_the_first() {
        let e = Error::Apply {
            failures: vec![
                Error::HunkFailed { file: "a".into(), line: 2, already_applied: true },
                Error::NoSuchFile { file: "b".into() },
            ],
        };
        assert_eq!(e.to_string(), "a: change at line 2 doesn't match the file\nerror: b: no such file");
        assert!(e.help().contains("-R"));
        let w = Error::PatchWrite { file: "f".into(), source: std::io::Error::other("full"), replaced: vec!["g".into()] };
        assert_eq!(w.to_string(), "can't write f: full (already replaced: g)");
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
