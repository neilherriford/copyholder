//! Spelling warnings (FR-008): unknown body words, by line, minus the user
//! dictionaries (contracts/files.md "Lookup").

pub mod hunspell;
#[cfg(target_os = "macos")]
pub mod macos;

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

use crate::error::{Error, Warning};

/// A spell checker.
pub trait Checker {
    /// The words in `words` (separated by single spaces) that it doesn't know.
    fn misspelled(&mut self, words: &str) -> Vec<String>;
}

/// The platform's checker: the macOS system checker when it can be set to
/// US English, otherwise the bundled Hunspell dictionary (research.md).
#[must_use]
pub fn system() -> Box<dyn Checker> {
    #[cfg(target_os = "macos")]
    if let Some(c) = macos::Macos::new() {
        return Box::new(c);
    }
    Box::new(hunspell::Hunspell::new())
}

/// Words the user accepts, from every dictionary file, combined.
#[derive(Debug, Clone, Default)]
pub struct UserDictionary {
    words: HashSet<String>,
}

impl UserDictionary {
    /// Loads and merges dictionary files: one word per line; blank lines and
    /// lines starting with `#` are ignored.
    ///
    /// # Errors
    /// A dictionary file that cannot be read.
    pub fn load(paths: &[PathBuf]) -> Result<Self, Error> {
        let mut words = HashSet::new();
        for path in paths {
            let text = std::fs::read_to_string(path).map_err(|source| Error::Read { path: path.clone(), source })?;
            words.extend(
                text.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                    .map(str::to_lowercase),
            );
        }
        Ok(Self { words })
    }

    fn accepts(&self, word: &str) -> bool {
        self.words.contains(&word.to_lowercase())
    }
}

/// Spelling warnings for a markdown body whose first line is `body_line`.
pub fn check(body: &str, body_line: usize, checker: &mut dyn Checker, user: &UserDictionary) -> Vec<Warning> {
    let mut seen = BTreeSet::new();
    for (i, line) in body.lines().enumerate() {
        let words = words(line);
        if words.is_empty() {
            continue;
        }
        let candidates: HashSet<&str> = words.iter().map(String::as_str).collect();
        for word in checker.misspelled(&words.join(" ")) {
            if candidates.contains(word.as_str()) && !user.accepts(&word) {
                seen.insert((body_line + i, word));
            }
        }
    }
    seen.into_iter().map(|(line, word)| Warning::Spelling { line, word }).collect()
}

/// The checkable words of one markdown line: link URLs, URLs, e-mail
/// addresses, paths and words with digits are skipped.
fn words(line: &str) -> Vec<String> {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find("](") {
        text.push_str(&rest[..i]);
        rest = rest[i..].find(')').map_or("", |j| &rest[i + j + 1..]);
    }
    text.push_str(rest);
    let mut out = Vec::new();
    for token in text.split_whitespace() {
        let skip = token.chars().any(|c| c.is_ascii_digit())
            || token.contains("://")
            || token.contains('@')
            || token.contains('/')
            || token.starts_with("www.");
        if skip {
            continue;
        }
        for part in token.split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '\u{2019}')) {
            let word = part.trim_matches(|c| c == '\'' || c == '\u{2019}').replace('\u{2019}', "'");
            if word.chars().count() > 1 {
                out.push(word);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Knows a fixed word list (case-insensitive).
    pub struct Fixed(pub Vec<&'static str>);

    impl Checker for Fixed {
        fn misspelled(&mut self, words: &str) -> Vec<String> {
            words
                .split(' ')
                .filter(|w| !self.0.iter().any(|k| k.eq_ignore_ascii_case(w)))
                .map(String::from)
                .collect()
        }
    }

    #[test]
    fn extracts_checkable_words() {
        assert_eq!(
            words("## Foo's *bar*, [baz](https://x.com/q) qux2 a@b.c www.x.com http://y — it’s co-wrote"),
            ["Foo's", "bar", "baz", "it's", "co", "wrote"]
        );
        assert!(words("|---|---|").is_empty());
    }

    #[test]
    fn warns_by_line_once_and_honors_user_dictionary() {
        let mut checker = Fixed(vec!["the", "cat", "sat"]);
        let body = "the cat\n\nteh cat sat teh\n- the Kubernetes\n";
        let warnings = check(body, 5, &mut checker, &UserDictionary::default());
        assert_eq!(warnings, vec![
            Warning::Spelling { line: 7, word: "teh".into() },
            Warning::Spelling { line: 8, word: "Kubernetes".into() },
        ]);
        let dir = tempfile::tempdir().unwrap();
        let dict = dir.path().join("dictionary.txt");
        std::fs::write(&dict, "# tech terms\n\nkubernetes\n").unwrap();
        let user = UserDictionary::load(&[dict]).unwrap();
        let warnings = check(body, 5, &mut checker, &user);
        assert_eq!(warnings, vec![Warning::Spelling { line: 7, word: "teh".into() }]);
    }

    #[test]
    fn unreadable_dictionary_is_an_error() {
        let e = UserDictionary::load(&[PathBuf::from("/nonexistent/dictionary.txt")]).unwrap_err();
        assert!(matches!(e, Error::Read { .. }));
    }

    #[test]
    fn system_checker_flags_misspellings() {
        let mut c = system();
        let bad = c.misspelled("the speling is wrnog");
        assert!(bad.contains(&"speling".to_string()) && bad.contains(&"wrnog".to_string()), "{bad:?}");
        assert!(!bad.contains(&"the".to_string()));
    }
}
