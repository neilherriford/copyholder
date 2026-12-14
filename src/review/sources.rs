//! What a review sends (FR-002), and the NEVER USE items (FR-007).
//! data-model.md `Source` and `NeverUse`.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::Error;
use crate::workspace::BANK_DIR;
use crate::workspace::init::RESUME;

/// data-model.md `Source.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Bank,
    WorkHistory,
    Job,
    Notes,
    Document,
}

impl SourceKind {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Bank => "bank",
            Self::WorkHistory => "work_history",
            Self::Job => "job",
            Self::Notes => "notes",
            Self::Document => "document",
        }
    }

    /// Whether figures and names in this source may back an added line (FR-006).
    #[must_use]
    pub fn backs_facts(self) -> bool {
        matches!(self, Self::Bank | Self::WorkHistory | Self::Document)
    }
}

/// data-model.md `Source`. `path` is relative to the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    pub path: PathBuf,
    pub text: String,
}

/// data-model.md `NeverUse`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeverUse {
    pub item: String,
    pub file: PathBuf,
}

/// Everything gathered for one review.
#[derive(Debug, Clone)]
pub struct Sources {
    /// The document under review; always first in `all`.
    pub all: Vec<Source>,
    pub never_use: Vec<NeverUse>,
    /// The application's folder names, split into words (FR-006's exemption).
    pub folder_words: Vec<String>,
    /// Bank files without a NEVER USE section (the bank resume is exempt).
    pub warnings: Vec<String>,
}

/// The work history's file name in the bank.
pub const WORK_HISTORY: &str = "work-history.markdown";
/// The application's job description and company notes.
pub const JOB: &str = "jd.markdown";
pub const NOTES: &str = "about.markdown";

fn read(root: &Path, rel: &Path) -> Result<Option<String>, Error> {
    match std::fs::read_to_string(root.join(rel)) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Read { path: rel.to_path_buf(), source }),
    }
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

impl Sources {
    /// Gathers the sources for `document`, which must be inside `root`.
    ///
    /// # Errors
    /// [`Error::Read`], [`Error::NoBank`], or [`Error::MissingJob`].
    pub fn gather(root: &Path, document: &Path) -> Result<Self, Error> {
        let doc_rel = document.strip_prefix(root).unwrap_or(document).to_path_buf();
        let app = doc_rel.parent().unwrap_or(Path::new("")).to_path_buf();
        let doc_text = std::fs::read_to_string(document)
            .map_err(|source| Error::Read { path: doc_rel.clone(), source })?;

        let job_rel = app.join(JOB);
        let job = read(root, &job_rel)?.filter(|t| !blank(t)).ok_or(Error::MissingJob { path: job_rel.clone() })?;

        let bank_dir = root.join(BANK_DIR);
        if !bank_dir.is_dir() {
            return Err(Error::NoBank { root: root.to_path_buf() });
        }
        let mut names: Vec<String> = std::fs::read_dir(&bank_dir)
            .map_err(|source| Error::Read { path: BANK_DIR.into(), source })?
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| Path::new(n).extension().is_some_and(|e| e.eq_ignore_ascii_case("markdown") || e.eq_ignore_ascii_case("md")))
            .collect();
        names.sort();

        let mut all = vec![Source { kind: SourceKind::Document, path: doc_rel, text: doc_text }];
        let mut never_use = Vec::new();
        let mut warnings = Vec::new();
        for name in names {
            let rel = Path::new(BANK_DIR).join(&name);
            let text = read(root, &rel)?.unwrap_or_default();
            let (has_section, items) = never_use_items(&text);
            never_use.extend(items.into_iter().map(|item| NeverUse { item, file: rel.clone() }));
            if !has_section && name != RESUME {
                warnings.push(format!("{} has no NEVER USE section; it lists nothing to avoid", rel.display()));
            }
            if blank(&text) {
                continue;
            }
            let kind = if name == WORK_HISTORY { SourceKind::WorkHistory } else { SourceKind::Bank };
            all.push(Source { kind, path: rel, text });
        }
        all.push(Source { kind: SourceKind::Job, path: job_rel, text: job });
        let notes_rel = app.join(NOTES);
        if let Some(text) = read(root, &notes_rel)?.filter(|t| !blank(t)) {
            all.push(Source { kind: SourceKind::Notes, path: notes_rel, text });
        }

        let folder_words = app
            .components()
            .flat_map(|c| c.as_os_str().to_string_lossy().split(['-', '_', ' ']).map(str::to_lowercase).collect::<Vec<_>>())
            .filter(|w| !w.is_empty())
            .collect();
        Ok(Self { all, never_use, folder_words, warnings })
    }

    /// The document under review.
    #[must_use]
    pub fn document(&self) -> &Source {
        &self.all[0]
    }

    /// The source a change names: by kind, and by file name or path.
    #[must_use]
    pub fn find(&self, kind: SourceKind, file: &str) -> Option<&Source> {
        let file = file.trim();
        let candidates = self.all.iter().filter(|s| s.kind == kind);
        if kind == SourceKind::Document {
            return candidates.into_iter().next();
        }
        candidates.into_iter().find(|s| {
            s.path == Path::new(file) || s.path.file_name().is_some_and(|n| n.to_string_lossy() == file)
        })
    }

    /// Total bytes sent.
    #[must_use]
    pub fn size(&self) -> usize {
        self.all.iter().map(|s| s.text.len()).sum()
    }
}

/// The list items under any `NEVER USE` heading, and whether there is such a heading.
#[must_use]
pub fn never_use_items(text: &str) -> (bool, Vec<String>) {
    let mut found = false;
    let mut inside = false;
    let mut items = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            inside = t.trim_start_matches('#').trim().eq_ignore_ascii_case("never use");
            found |= inside;
            continue;
        }
        if !inside {
            continue;
        }
        let item = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("+ "))
            .or_else(|| {
                let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                (digits > 0).then(|| &t[digits..]).and_then(|r| r.strip_prefix(". "))
            });
        if let Some(item) = item.map(str::trim).filter(|i| !i.is_empty()) {
            items.push(item.to_string());
        }
    }
    (found, items)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small workspace: bank files, an application with a resume, a job and notes.
    pub(crate) fn workspace(files: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let path = root.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        root
    }

    #[test]
    fn never_use_items_come_from_any_never_use_heading() {
        let text = "# Profiles\n\n- keep\n\n## NEVER USE\n\n- Kubernetes\n* rockstar\n1. ninja\n\n## Other\n- no\n### never use\n+ guru\n";
        let (found, items) = never_use_items(text);
        assert!(found);
        assert_eq!(items, ["Kubernetes", "rockstar", "ninja", "guru"]);
        assert_eq!(never_use_items("# Bullets\n- a\n"), (false, vec![]));
        assert_eq!(never_use_items("## NEVER USE\n"), (true, vec![]));
    }

    #[test]
    fn gathers_document_bank_job_and_notes() {
        let root = workspace(&[
            ("bank/resume.markdown", ""),
            ("bank/bullets.markdown", "# Bullets\n- Built X\n## NEVER USE\n- Kubernetes\n"),
            ("bank/work-history.markdown", "# Work History\nQux Corp\n"),
            ("bank/notes.txt", "ignored"),
            ("acme/staff-engineer/resume.markdown", "# Me\n"),
            ("acme/staff-engineer/jd.markdown", "Wanted: Kafka\n"),
            ("acme/staff-engineer/about.markdown", "Acme makes anvils\n"),
        ]);
        let doc = root.path().join("acme/staff-engineer/resume.markdown");
        let s = Sources::gather(root.path(), &doc).unwrap();
        let kinds: Vec<_> = s.all.iter().map(|s| (s.kind, s.path.display().to_string())).collect();
        assert_eq!(
            kinds,
            [
                (SourceKind::Document, "acme/staff-engineer/resume.markdown".into()),
                (SourceKind::Bank, "bank/bullets.markdown".into()),
                (SourceKind::WorkHistory, "bank/work-history.markdown".into()),
                (SourceKind::Job, "acme/staff-engineer/jd.markdown".into()),
                (SourceKind::Notes, "acme/staff-engineer/about.markdown".into()),
            ],
            "the empty bank resume isn't sent"
        );
        assert_eq!(s.never_use, [NeverUse { item: "Kubernetes".into(), file: "bank/bullets.markdown".into() }]);
        assert_eq!(s.warnings, ["bank/work-history.markdown has no NEVER USE section; it lists nothing to avoid"]);
        assert_eq!(s.folder_words, ["acme", "staff", "engineer"]);
        assert_eq!(s.document().text, "# Me\n");
        assert_eq!(s.size(), s.all.iter().map(|x| x.text.len()).sum::<usize>());
        assert_eq!(s.find(SourceKind::Bank, "bullets.markdown").unwrap().path, Path::new("bank/bullets.markdown"));
        assert!(s.find(SourceKind::Bank, "bank/bullets.markdown").is_some());
        assert!(s.find(SourceKind::Bank, "work-history.markdown").is_none(), "kind must match");
        assert!(s.find(SourceKind::Document, "anything").is_some());
        assert!(SourceKind::WorkHistory.backs_facts() && !SourceKind::Job.backs_facts());
        assert_eq!(SourceKind::WorkHistory.name(), "work_history");
    }

    #[test]
    fn missing_pieces_are_errors() {
        let root = workspace(&[("a/b/resume.markdown", "x"), ("a/b/jd.markdown", " \n")]);
        let doc = root.path().join("a/b/resume.markdown");
        assert!(matches!(Sources::gather(root.path(), &doc), Err(Error::MissingJob { .. })), "empty job");
        std::fs::write(root.path().join("a/b/jd.markdown"), "job").unwrap();
        assert!(matches!(Sources::gather(root.path(), &doc), Err(Error::NoBank { .. })));
        std::fs::remove_file(root.path().join("a/b/jd.markdown")).unwrap();
        assert!(matches!(Sources::gather(root.path(), &doc), Err(Error::MissingJob { .. })), "no job");
        let missing = root.path().join("a/b/nope.markdown");
        assert!(matches!(Sources::gather(root.path(), &missing), Err(Error::Read { .. })));
        assert_eq!(
            [SourceKind::Bank, SourceKind::Job, SourceKind::Notes, SourceKind::Document].map(SourceKind::name),
            ["bank", "job", "notes", "document"]
        );
    }
}
