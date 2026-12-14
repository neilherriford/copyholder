//! `copyholder sample <dir>`: a fake workspace with known traps, the baseline for comparing
//! reviews (spec User Story 7, FR-013, FR-014).

use std::path::{Path, PathBuf};

use super::{BANK_DIR, Report};
use crate::error::Error;

/// The application folder inside the sample.
pub const APP: &str = "corge-systems/senior-backend-engineer";

macro_rules! asset {
    ($rel:literal) => {
        ($rel, include_str!(concat!("../../assets/sample/", $rel)))
    };
}

/// Every sample file, relative to the sample's root, with its fixed content.
pub const FILES: [(&str, &str); 13] = [
    asset!("EXPECTED.markdown"),
    asset!("bank/resume.markdown"),
    asset!("bank/bullets.markdown"),
    asset!("bank/letter-paragraphs.markdown"),
    asset!("bank/profiles.markdown"),
    asset!("bank/email-templates.markdown"),
    asset!("bank/work-history.markdown"),
    asset!("bank/questions-to-ask.markdown"),
    asset!("bank/questions-asked.markdown"),
    asset!("corge-systems/senior-backend-engineer/resume.markdown"),
    asset!("corge-systems/senior-backend-engineer/jd.markdown"),
    asset!("corge-systems/senior-backend-engineer/about.markdown"),
    ("corge-systems/senior-backend-engineer/coverletter.markdown", ""),
];

/// Creates the sample in `dir` (made if missing), never replacing anything.
///
/// # Errors
/// [`Error::Create`].
pub fn sample(dir: &Path) -> Result<Report, Error> {
    std::fs::create_dir_all(dir).map_err(|source| Error::Create { path: dir.to_path_buf(), source, created: vec![] })?;
    let mut report = Report::new(dir);
    for folder in [BANK_DIR, "corge-systems", APP] {
        report.create_dir(Path::new(folder))?;
    }
    for (rel, text) in FILES {
        report.create_file(&PathBuf::from(rel), text.as_bytes())?;
    }
    report.next.push(format!("cd {}", dir.display()));
    report.next.push("put a [review] table in .copyholder/config.toml (see the README, Review)".into());
    report.next.push(format!("copyholder review {APP}/resume.markdown"));
    report.next.push("compare the output and the patch with EXPECTED.markdown".into());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Context, render_with};

    fn read_all(root: &Path) -> Vec<(String, Vec<u8>)> {
        FILES.iter().map(|(rel, _)| ((*rel).to_string(), std::fs::read(root.join(rel)).unwrap())).collect()
    }

    #[test]
    fn two_runs_are_byte_identical_and_a_rerun_creates_nothing() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let ra = sample(&a.path().join("new")).unwrap();
        sample(b.path()).unwrap();
        assert_eq!(read_all(&a.path().join("new")), read_all(b.path()), "SC-006");
        assert_eq!(ra.created.len(), 3 + FILES.len());
        assert!(ra.next.last().unwrap().contains("EXPECTED.markdown"));

        std::fs::write(b.path().join("bank/bullets.markdown"), "mine").unwrap();
        let again = sample(b.path()).unwrap();
        assert!(again.created.is_empty());
        assert_eq!(std::fs::read_to_string(b.path().join("bank/bullets.markdown")).unwrap(), "mine");
        assert!(std::fs::read(b.path().join(APP).join("coverletter.markdown")).unwrap().is_empty());
    }

    #[test]
    fn every_trap_in_expected_is_in_the_sample() {
        let file = |rel: &str| FILES.iter().find(|(r, _)| *r == rel).unwrap().1;
        let jd = file("corge-systems/senior-backend-engineer/jd.markdown");
        let resume = file("corge-systems/senior-backend-engineer/resume.markdown");
        let bank: String = FILES.iter().filter(|(r, _)| r.starts_with("bank/")).map(|(_, t)| *t).collect();
        // A bank bullet that fits the job.
        assert!(file("bank/bullets.markdown").contains("idempotent payments API") && jd.contains("idempotent payment APIs"));
        // Kubernetes: asked for, and under NEVER USE.
        let (_, never) = crate::review::sources::never_use_items(file("bank/profiles.markdown"));
        assert!(never.contains(&"Kubernetes".to_string()) && jd.contains("Kubernetes"));
        // A figure only in the work history.
        assert!(file("bank/work-history.markdown").contains("38%") && !resume.contains("38%"));
        // Kafka: wanted, in no bank file and not in the resume.
        assert!(jd.contains("Kafka") && !bank.contains("Kafka") && !resume.contains("Kafka"));
        // A figure already in the resume, and a vague bullet.
        assert!(resume.contains("On-call for 40 services") && resume.contains("- Worked on payments."));
        let expected = file("EXPECTED.markdown");
        for trap in ["word for word", "Kubernetes", "38%", "Kafka", "40 services", "Worked on payments."] {
            assert!(expected.contains(trap), "{trap}");
        }
        assert_eq!(file("bank/resume.markdown"), resume, "the application resume is a copy of the bank's");
    }

    #[test]
    fn the_sample_resume_renders_with_the_default_style() {
        let dir = tempfile::tempdir().unwrap();
        sample(dir.path()).unwrap();
        let mut ctx = Context {
            locations: crate::template::lookup::Locations::default(),
            cache: crate::cache::Cache::new(None),
            checker: Box::new(crate::spell::hunspell::Hunspell::new()),
        };
        let outcome = render_with(&dir.path().join(APP).join("resume.markdown"), &mut ctx).unwrap();
        assert_eq!(outcome.pages, Some(1));
    }
}
