//! `copyholder init`: create the bank (spec FR-002, FR-003).

use std::path::Path;

use super::{BANK_DIR, Report, Workspace};
use crate::error::Error;

/// A bank file (data-model.md `BankFile`). An empty title means the file starts empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankFile {
    pub name: &'static str,
    pub title: &'static str,
}

/// The bank resume's file name; every application's resume is copied from it.
pub const RESUME: &str = "resume.markdown";

/// Every bank file, in the order they are created.
pub const BANK: [BankFile; 8] = [
    BankFile { name: RESUME, title: "" },
    BankFile { name: "bullets.markdown", title: "Bullets" },
    BankFile { name: "letter-paragraphs.markdown", title: "Letter Paragraphs" },
    BankFile { name: "profiles.markdown", title: "Profiles" },
    BankFile { name: "email-templates.markdown", title: "Email Templates" },
    BankFile { name: "work-history.markdown", title: "Work History" },
    BankFile { name: "questions-to-ask.markdown", title: "Questions to Ask" },
    BankFile { name: "questions-asked.markdown", title: "Questions Asked" },
];

impl BankFile {
    /// The file's starting content (contracts/cli.md, "Bank file content").
    #[must_use]
    pub fn content(&self) -> String {
        if self.title.is_empty() { String::new() } else { format!("# {}\n\n## NEVER USE\n", self.title) }
    }
}

/// Creates `bank/` and any missing bank file, leaving existing ones untouched.
///
/// # Errors
/// [`Error::Create`] if something can't be written.
pub fn init(ws: &Workspace) -> Result<Report, Error> {
    let mut report = Report::new(&ws.root);
    let bank = Path::new(BANK_DIR);
    report.create_dir(bank)?;
    for file in BANK {
        report.create_file(&bank.join(file.name), file.content().as_bytes())?;
    }
    report.next.push(format!("write your resume in {BANK_DIR}/{RESUME}"));
    report.next.push("copyholder start <company> <position>".into());
    ws.git_hint(&mut report.next);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn ws(root: &Path) -> Workspace {
        Workspace { root: root.to_path_buf(), in_git: false }
    }

    #[test]
    fn creates_the_bank_in_an_empty_folder() {
        let root = tempfile::tempdir().unwrap();
        let r = init(&ws(root.path())).unwrap();
        assert_eq!(r.created.len(), 9, "the folder and eight files");
        assert!(r.skipped.is_empty());
        let bank = root.path().join(BANK_DIR);
        assert_eq!(std::fs::read(bank.join(RESUME)).unwrap(), b"", "the resume starts empty");
        assert_eq!(
            std::fs::read_to_string(bank.join("questions-to-ask.markdown")).unwrap(),
            "# Questions to Ask\n\n## NEVER USE\n"
        );
        assert!(r.next.iter().any(|n| n.contains("copyholder start")));
        assert_eq!(r.next.last().map(String::as_str), Some("git init"));
    }

    #[test]
    fn rerun_adds_only_what_is_missing() {
        let root = tempfile::tempdir().unwrap();
        init(&ws(root.path())).unwrap();
        let bank = root.path().join(BANK_DIR);
        std::fs::remove_file(bank.join("profiles.markdown")).unwrap();
        std::fs::write(bank.join("bullets.markdown"), "mine").unwrap();
        let r = init(&ws(root.path())).unwrap();
        assert_eq!(r.created, [PathBuf::from("bank/profiles.markdown")]);
        assert_eq!(r.skipped.len(), 8);
        assert_eq!(std::fs::read_to_string(bank.join("bullets.markdown")).unwrap(), "mine");

        let again = init(&ws(root.path())).unwrap();
        assert!(again.created.is_empty(), "a second run creates nothing");
        assert_eq!(again.skipped.len(), 9);
    }

    #[test]
    fn inside_git_there_is_no_git_hint() {
        let root = tempfile::tempdir().unwrap();
        let r = init(&Workspace { root: root.path().to_path_buf(), in_git: true }).unwrap();
        assert!(!r.next.iter().any(|n| n == "git init"));
    }
}
