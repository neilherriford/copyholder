//! `copyholder start <company> <position>`: create an application folder (spec FR-004).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::init::RESUME;
use super::slug::slug;
use super::{BANK_DIR, Report, Workspace};
use crate::error::Error;

/// The empty files each application starts with, after the resume.
pub const EMPTY_FILES: [&str; 3] = ["jd.markdown", "about.markdown", "coverletter.markdown"];

/// Creates `<company>/<position>/` with a copy of the bank resume and the empty files,
/// skipping anything that already exists. Everything is checked before anything is created.
///
/// # Errors
/// [`Error::EmptyName`] or [`Error::ReservedName`] for an unusable name, [`Error::MissingBank`]
/// without a bank resume, [`Error::Read`] if it can't be read, and [`Error::Create`].
pub fn start(ws: &Workspace, company: &str, position: &str) -> Result<Report, Error> {
    let company_dir = slug("company", company)?;
    let position_dir = slug("position", position)?;
    if company_dir == BANK_DIR {
        return Err(Error::ReservedName { arg: "company", value: company.into(), name: company_dir });
    }
    let bank_resume = Path::new(BANK_DIR).join(RESUME);
    let resume = std::fs::read(ws.root.join(&bank_resume)).map_err(|source| match source.kind() {
        ErrorKind::NotFound => Error::MissingBank { path: bank_resume.clone() },
        _ => Error::Read { path: bank_resume.clone(), source },
    })?;

    let mut report = Report::new(&ws.root);
    let company_path = PathBuf::from(&company_dir);
    let app = company_path.join(&position_dir);
    report.create_dir(&company_path)?;
    report.create_dir(&app)?;
    report.create_file(&app.join(RESUME), &resume)?;
    for name in EMPTY_FILES {
        report.create_file(&app.join(name), b"")?;
    }

    let app = app.display();
    report.next.push(format!("paste the job description into {app}/jd.markdown"));
    report.next.push(format!("note what you know about the company in {app}/about.markdown"));
    if resume.iter().all(u8::is_ascii_whitespace) {
        report.next.push(format!("write your resume in {app}/{RESUME} (the bank resume is empty)"));
    } else {
        report.next.push(format!("copyholder render {app}/{RESUME}"));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::init::init;

    fn workspace(resume: &str) -> (tempfile::TempDir, Workspace) {
        let root = tempfile::tempdir().unwrap();
        let ws = Workspace { root: root.path().to_path_buf(), in_git: false };
        init(&ws, &mut crate::review::setup::template).unwrap();
        std::fs::write(root.path().join("bank/resume.markdown"), resume).unwrap();
        (root, ws)
    }

    fn files_under(root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path.clone());
                }
                out.push(path);
            }
        }
        out.sort();
        out
    }

    #[test]
    fn creates_the_application_with_an_exact_resume_copy() {
        let (root, ws) = workspace("+++\nname = \"Foo Bar\"\n+++\n# Profile\n\nLorem ipsum.\n");
        let r = start(&ws, "Acme", "Staff Engineer").unwrap();
        let app = root.path().join("acme/staff-engineer");
        assert_eq!(
            std::fs::read(app.join(RESUME)).unwrap(),
            std::fs::read(root.path().join("bank/resume.markdown")).unwrap()
        );
        for name in EMPTY_FILES {
            assert_eq!(std::fs::read(app.join(name)).unwrap(), b"", "{name}");
        }
        assert_eq!(r.created.len(), 6);
        assert!(r.next.iter().any(|n| n == "copyholder render acme/staff-engineer/resume.markdown"));
        assert!(!r.next.iter().any(|n| n == "git init"), "only init suggests git init");
    }

    #[test]
    fn one_company_holds_several_positions() {
        let (root, ws) = workspace("x\n");
        start(&ws, "Acme", "Staff Engineer").unwrap();
        let r = start(&ws, "Acme", "Principal Engineer").unwrap();
        assert_eq!(r.skipped, [PathBuf::from("acme/")]);
        assert!(root.path().join("acme/staff-engineer").is_dir());
        assert!(root.path().join("acme/principal-engineer").is_dir());
    }

    #[test]
    fn rerun_changes_nothing_and_reports_everything_skipped() {
        let (root, ws) = workspace("x\n");
        start(&ws, "Acme, Inc.", "Staff Engineer").unwrap();
        let app = root.path().join("acme-inc/staff-engineer");
        std::fs::write(app.join("jd.markdown"), "edited jd").unwrap();
        std::fs::write(app.join(RESUME), "tailored").unwrap();
        std::fs::write(root.path().join("bank/resume.markdown"), "newer bank").unwrap();
        let before: Vec<_> = files_under(root.path()).into_iter().map(|p| (p.clone(), std::fs::read(&p).ok())).collect();

        let r = start(&ws, "acme inc", "staff engineer").unwrap();
        assert!(r.created.is_empty(), "same folder name, same application");
        assert_eq!(r.skipped.len(), 6);
        let after: Vec<_> = files_under(root.path()).into_iter().map(|p| (p.clone(), std::fs::read(&p).ok())).collect();
        assert_eq!(before, after, "no file changed or appeared");
    }

    #[test]
    fn a_partly_created_application_is_filled_in() {
        let (root, ws) = workspace("x\n");
        start(&ws, "Acme", "Engineer").unwrap();
        std::fs::remove_file(root.path().join("acme/engineer/about.markdown")).unwrap();
        let r = start(&ws, "Acme", "Engineer").unwrap();
        assert_eq!(r.created, [PathBuf::from("acme/engineer/about.markdown")]);
        assert_eq!(r.skipped.len(), 5);
    }

    #[test]
    fn an_empty_bank_resume_points_at_writing_one() {
        let (_root, ws) = workspace("");
        let r = start(&ws, "Acme", "Engineer").unwrap();
        assert!(r.next.iter().any(|n| n.contains("the bank resume is empty")));
        assert!(!r.next.iter().any(|n| n.starts_with("copyholder render")));
    }

    #[test]
    fn failures_create_nothing() {
        let root = tempfile::tempdir().unwrap();
        let ws = Workspace { root: root.path().to_path_buf(), in_git: true };
        let e = start(&ws, "Acme", "Engineer").unwrap_err();
        let Error::MissingBank { path } = &e else { panic!("{e}") };
        assert_eq!(path, Path::new("bank/resume.markdown"));
        assert!(e.help().contains("copyholder init"));
        assert!(files_under(root.path()).is_empty(), "nothing created without a bank");

        std::fs::create_dir(root.path().join(BANK_DIR)).unwrap();
        std::fs::write(root.path().join("bank/resume.markdown"), "x").unwrap();
        let before = files_under(root.path());
        for (company, position) in [("!!!", "x"), ("Acme", ""), ("Bank", "x"), (" BANK! ", "x")] {
            assert!(start(&ws, company, position).is_err(), "{company:?} {position:?}");
            assert_eq!(files_under(root.path()), before, "{company:?} {position:?}");
        }
        assert!(matches!(start(&ws, "Bank", "x"), Err(Error::ReservedName { .. })));
        assert!(matches!(start(&ws, "Acme", "!!"), Err(Error::EmptyName { arg: "position", .. })));
    }

    #[test]
    fn names_never_escape_the_workspace() {
        let (root, ws) = workspace("x\n");
        start(&ws, "../../evil", "a/b/../c").unwrap();
        assert!(root.path().join("evil/a-b-c/resume.markdown").is_file());
    }

    #[test]
    fn an_unreadable_bank_resume_is_a_read_error() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("bank/resume.markdown")).unwrap();
        let ws = Workspace { root: root.path().to_path_buf(), in_git: true };
        assert!(matches!(start(&ws, "Acme", "Engineer"), Err(Error::Read { .. })));
    }
}
