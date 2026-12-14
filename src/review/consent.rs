//! Consent before sending (FR-011): a preview, a yes, and a record per workspace, provider and
//! model, kept in the user's data folder (data-model.md `ConsentRecord`).

use std::fmt::Write as _;
use std::io::{BufRead, IsTerminal, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::config::Provider;
use super::sources::Sources;
use crate::error::Error;
use crate::workspace::BANK_DIR;

/// data-model.md `ConsentRecord`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentRecord {
    pub workspace: PathBuf,
    pub provider: Provider,
    pub model: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    consent: Vec<ConsentRecord>,
}

/// How the question is asked; tests answer it themselves.
pub trait Ask {
    fn is_terminal(&self) -> bool;
    /// Shows `preview` and returns whether the answer was yes.
    fn ask(&mut self, preview: &str) -> bool;
}

/// Asks on stderr and reads the answer from stdin.
pub struct Terminal;

impl Ask for Terminal {
    fn is_terminal(&self) -> bool {
        std::io::stdin().is_terminal()
    }

    fn ask(&mut self, preview: &str) -> bool {
        eprint!("{preview}");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
    }
}

#[allow(clippy::cast_precision_loss)] // file sizes far below 2^52 bytes
fn kb(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0)
}

/// The preview for `review` (specs/003-review-patch contracts/cli.md "Consent preview").
#[must_use]
pub fn preview(provider: Provider, model: &str, sources: &Sources) -> String {
    let (bank, others): (Vec<_>, Vec<_>) = sources.all.iter().partition(|s| s.path.starts_with(BANK_DIR));
    let mut items: Vec<(String, usize)> = others.iter().map(|s| (s.path.display().to_string(), s.text.len())).collect();
    if !bank.is_empty() {
        items.push((bank_label(bank.len()), bank.iter().map(|s| s.text.len()).sum()));
    }
    preview_items("review", provider, model, &items)
}

/// `bank/ (N files)`.
#[must_use]
pub fn bank_label(files: usize) -> String {
    format!("{BANK_DIR}/ ({files} file{})", if files == 1 { "" } else { "s" })
}

/// A preview listing each item that `command` will send, with its size.
#[must_use]
pub fn preview_items(command: &str, provider: Provider, model: &str, items: &[(String, usize)]) -> String {
    let mut out = format!("{command} will send to {provider} ({model}):\n");
    for (label, bytes) in items {
        let _ = writeln!(out, "  {label:<42} {:>9}", kb(*bytes));
    }
    out.push_str("send? [y/N] ");
    out
}

fn load(store: &Path) -> Result<Store, Error> {
    match std::fs::read_to_string(store) {
        Ok(text) => toml::from_str(&text).map_err(|e| Error::Config { path: store.to_path_buf(), message: e.message().into() }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(source) => Err(Error::Read { path: store.to_path_buf(), source }),
    }
}

fn save(path: &Path, store: &Store) -> Result<(), Error> {
    let write = |source| Error::Write { path: path.to_path_buf(), source };
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(write)?;
    let text = toml::to_string(store).map_err(|e| write(std::io::Error::other(e)))?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(write)?;
    tmp.write_all(text.as_bytes()).map_err(write)?;
    tmp.persist(path).map_err(|e| write(e.error))?;
    Ok(())
}

/// Whether consent is recorded for `record`.
///
/// # Errors
/// [`Error::Read`] or [`Error::Config`] if the store can't be read.
pub fn recorded(store: &Path, record: &ConsentRecord) -> Result<bool, Error> {
    Ok(load(store)?.consent.contains(record))
}

/// Proceeds only with consent: recorded already, given by `--yes`, or answered yes. A new
/// consent is recorded.
///
/// # Errors
/// [`Error::NoConsent`] when declined or there's no terminal to ask on; store errors.
pub fn ensure(store: &Path, record: &ConsentRecord, preview: &str, yes: bool, ask: &mut dyn Ask) -> Result<(), Error> {
    if recorded(store, record)? {
        return Ok(());
    }
    if !yes {
        if !ask.is_terminal() {
            return Err(Error::NoConsent { declined: false });
        }
        if !ask.ask(preview) {
            return Err(Error::NoConsent { declined: true });
        }
    }
    let mut all = load(store)?;
    all.consent.push(record.clone());
    save(store, &all)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::review::sources::tests::workspace;

    /// Answers with `answer`; counts the questions.
    pub(crate) struct Scripted {
        pub terminal: bool,
        pub answer: bool,
        pub asked: usize,
    }

    impl Ask for Scripted {
        fn is_terminal(&self) -> bool {
            self.terminal
        }
        fn ask(&mut self, _: &str) -> bool {
            self.asked += 1;
            self.answer
        }
    }

    fn record(provider: Provider, model: &str) -> ConsentRecord {
        ConsentRecord { workspace: "/w".into(), provider, model: model.into() }
    }

    #[test]
    fn asks_once_then_remembers_per_provider_and_model() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("data/consent.toml");
        let mut ask = Scripted { terminal: true, answer: true, asked: 0 };
        let r = record(Provider::Ollama, "qwen");
        ensure(&store, &r, "p", false, &mut ask).unwrap();
        ensure(&store, &r, "p", false, &mut ask).unwrap();
        assert_eq!(ask.asked, 1, "a recorded consent isn't asked again");
        ensure(&store, &record(Provider::Ollama, "other"), "p", false, &mut ask).unwrap();
        assert_eq!(ask.asked, 2, "a different model is asked again");
        ensure(&store, &record(Provider::Anthropic, "qwen"), "p", false, &mut ask).unwrap();
        assert_eq!(ask.asked, 3, "a different provider is asked again");
        assert!(recorded(&store, &r).unwrap());
    }

    #[test]
    fn declined_or_no_terminal_is_an_error_and_records_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("consent.toml");
        let r = record(Provider::Ollama, "qwen");
        let mut no = Scripted { terminal: true, answer: false, asked: 0 };
        assert!(matches!(ensure(&store, &r, "p", false, &mut no), Err(Error::NoConsent { declined: true })));
        let mut pipe = Scripted { terminal: false, answer: true, asked: 0 };
        assert!(matches!(ensure(&store, &r, "p", false, &mut pipe), Err(Error::NoConsent { declined: false })));
        assert_eq!(pipe.asked, 0);
        assert!(!store.exists());

        ensure(&store, &r, "p", true, &mut pipe).unwrap();
        assert_eq!(pipe.asked, 0, "--yes doesn't ask");
        assert!(recorded(&store, &r).unwrap(), "--yes records consent");
    }

    #[test]
    fn a_damaged_store_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("consent.toml");
        std::fs::write(&store, "consent = 3").unwrap();
        assert!(matches!(recorded(&store, &record(Provider::Ollama, "m")), Err(Error::Config { .. })));
        assert!(matches!(recorded(dir.path(), &record(Provider::Ollama, "m")), Err(Error::Read { .. })));
    }

    #[test]
    fn preview_lists_files_sizes_provider_and_model() {
        let root = workspace(&[
            ("bank/bullets.markdown", "- a\n## NEVER USE\n"),
            ("bank/profiles.markdown", "- b\n## NEVER USE\n"),
            ("a/b/resume.markdown", &"x".repeat(2048)),
            ("a/b/jd.markdown", "job\n"),
        ]);
        let s = Sources::gather(root.path(), &root.path().join("a/b/resume.markdown")).unwrap();
        let p = preview(Provider::Anthropic, "claude-opus-5-5", &s);
        assert!(p.starts_with("review will send to anthropic (claude-opus-5-5):\n"), "{p}");
        assert!(p.contains("  a/b/resume.markdown") && p.contains("2.0 KB"), "{p}");
        assert!(p.contains("bank/ (2 files)"), "{p}");
        assert!(p.ends_with("send? [y/N] "));
        let b = preview_items("bank", Provider::Ollama, "m", &[("3 candidate lines from r.md".into(), 410), (bank_label(1), 10)]);
        assert_eq!(
            b,
            "bank will send to ollama (m):\n  3 candidate lines from r.md                   0.4 KB\n  bank/ (1 file)                                0.0 KB\nsend? [y/N] "
        );
    }
}
