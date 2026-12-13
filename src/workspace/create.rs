//! Create-only writes and the report of what was created (spec FR-001, FR-008).

use std::fmt;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::error::Error;

/// What a command created and skipped, and what to do next (data-model.md `Report`).
/// Paths are relative to the workspace; folders end in `/`.
#[derive(Debug)]
pub struct Report {
    root: PathBuf,
    pub created: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
    pub next: Vec<String>,
}

fn as_dir(rel: &Path) -> PathBuf {
    let mut s = rel.as_os_str().to_owned();
    s.push("/");
    s.into()
}

impl Report {
    #[must_use]
    pub fn new(root: &Path) -> Self {
        Self { root: root.to_path_buf(), created: Vec::new(), skipped: Vec::new(), next: Vec::new() }
    }

    fn fail(&self, rel: &Path, source: std::io::Error) -> Error {
        Error::Create { path: rel.to_path_buf(), source, created: self.created.clone() }
    }

    /// Creates the folder `rel` unless it already exists.
    ///
    /// # Errors
    /// [`Error::Create`] if it can't be made, or a file has that name.
    pub fn create_dir(&mut self, rel: &Path) -> Result<(), Error> {
        let path = self.root.join(rel);
        match std::fs::create_dir(&path) {
            Ok(()) => self.created.push(as_dir(rel)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists && path.is_dir() => self.skipped.push(as_dir(rel)),
            Err(e) => return Err(self.fail(rel, e)),
        }
        Ok(())
    }

    /// Creates the file `rel` holding `bytes`, unless something already has that name, in which
    /// case it is left exactly as it is. The bytes go to a temporary file first, which is then
    /// moved into place only if the name is still free, so a failure never leaves a partial file.
    ///
    /// # Errors
    /// [`Error::Create`] if the file can't be written.
    pub fn create_file(&mut self, rel: &Path, bytes: &[u8]) -> Result<(), Error> {
        let path = self.root.join(rel);
        if path.symlink_metadata().is_ok() {
            self.skipped.push(rel.to_path_buf());
            return Ok(());
        }
        let dir = path.parent().unwrap_or(&self.root);
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| self.fail(rel, e))?;
        tmp.write_all(bytes).map_err(|e| self.fail(rel, e))?;
        match tmp.persist_noclobber(&path) {
            Ok(_) => self.created.push(rel.to_path_buf()),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => self.skipped.push(rel.to_path_buf()),
            Err(e) => return Err(self.fail(rel, e.error)),
        }
        Ok(())
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sections: [(&str, Vec<String>); 3] = [
            ("created:", self.created.iter().map(|p| p.display().to_string()).collect()),
            ("skipped (already existed):", self.skipped.iter().map(|p| p.display().to_string()).collect()),
            ("next:", self.next.clone()),
        ];
        for (heading, items) in sections.iter().filter(|(_, items)| !items.is_empty()) {
            writeln!(f, "{heading}")?;
            for item in items {
                writeln!(f, "  {item}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_then_skips_and_never_touches_existing_files() {
        let root = tempfile::tempdir().unwrap();
        let mut r = Report::new(root.path());
        r.create_dir(Path::new("a")).unwrap();
        r.create_file(Path::new("a/x.markdown"), b"first").unwrap();
        assert_eq!(r.created, [PathBuf::from("a/"), PathBuf::from("a/x.markdown")]);

        std::fs::write(root.path().join("a/x.markdown"), b"edited").unwrap();
        let mut r = Report::new(root.path());
        r.create_dir(Path::new("a")).unwrap();
        r.create_file(Path::new("a/x.markdown"), b"second").unwrap();
        assert!(r.created.is_empty());
        assert_eq!(r.skipped, [PathBuf::from("a/"), PathBuf::from("a/x.markdown")]);
        assert_eq!(std::fs::read(root.path().join("a/x.markdown")).unwrap(), b"edited");
        let leftovers = std::fs::read_dir(root.path().join("a")).unwrap().count();
        assert_eq!(leftovers, 1, "no temporary files left behind");
    }

    #[test]
    fn a_file_where_a_folder_should_be_is_an_error() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a"), b"").unwrap();
        let mut r = Report::new(root.path());
        let e = r.create_dir(Path::new("a")).unwrap_err();
        assert!(matches!(e, Error::Create { .. }));
        assert_eq!(std::fs::read(root.path().join("a")).unwrap(), b"");
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_folder_reports_what_was_already_created() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let mut r = Report::new(root.path());
        r.create_dir(Path::new("a")).unwrap();
        let locked = root.path().join("a");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let file = r.create_file(Path::new("a/x.markdown"), b"x");
        let dir = r.create_dir(Path::new("a/b"));
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        for result in [file, dir] {
            let Err(Error::Create { path, created, .. }) = result else { panic!("expected a create error") };
            assert!(path.starts_with("a"));
            assert_eq!(created, [PathBuf::from("a/")]);
        }
    }

    #[test]
    fn display_lists_only_non_empty_sections_in_order() {
        let mut r = Report::new(Path::new("."));
        r.created.push("acme/staff/".into());
        r.next.push("git init".into());
        assert_eq!(r.to_string(), "created:\n  acme/staff/\nnext:\n  git init\n");
        r.skipped.push("acme/".into());
        assert_eq!(
            r.to_string(),
            "created:\n  acme/staff/\nskipped (already existed):\n  acme/\nnext:\n  git init\n"
        );
    }
}
