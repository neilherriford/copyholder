//! The job-search workspace: a bank of reusable material and one folder per application.
//! See specs/002-workspace-start.

pub mod create;
pub mod init;
pub mod sample;
pub mod slug;
pub mod start;

use std::path::{Path, PathBuf};

pub use create::Report;
pub use init::init;
pub use sample::sample;
pub use start::start;

/// The bank folder's name, at the workspace root.
pub const BANK_DIR: &str = "bank";

/// Where the commands work (data-model.md `Workspace`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// The nearest folder at or above the current one holding `bank/`, else the current one.
    pub root: PathBuf,
    /// Whether `root` is inside a git repository.
    pub in_git: bool,
}

impl Workspace {
    /// Finds the workspace for `cwd`, which should be absolute.
    #[must_use]
    pub fn discover(cwd: &Path) -> Self {
        let root = cwd.ancestors().find(|d| d.join(BANK_DIR).is_dir()).unwrap_or(cwd).to_path_buf();
        let in_git = root.ancestors().any(|d| d.join(".git").exists());
        Self { root, in_git }
    }

    /// Adds `git init` to the next steps outside a repository (FR-010; `init` only).
    fn git_hint(&self, next: &mut Vec<String>) {
        if !self.in_git {
            next.push("git init".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_nearest_folder_with_a_bank() {
        let root = tempfile::tempdir().unwrap();
        let deep = root.path().join("acme/staff");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(Workspace::discover(&deep).root, deep, "no bank: the current folder");
        std::fs::create_dir(root.path().join(BANK_DIR)).unwrap();
        assert_eq!(Workspace::discover(&deep).root, root.path());
    }

    #[test]
    fn detects_git_at_or_above_the_workspace() {
        let root = tempfile::tempdir().unwrap();
        let ws = root.path().join("search");
        std::fs::create_dir(&ws).unwrap();
        let outside = Workspace::discover(&ws).in_git;
        std::fs::create_dir(root.path().join(".git")).unwrap();
        assert!(Workspace::discover(&ws).in_git);
        // Temporary folders are normally outside any repository.
        if !root.path().ancestors().skip(1).any(|d| d.join(".git").exists()) {
            assert!(!outside);
        }
        let mut next = Vec::new();
        Workspace { root: ws.clone(), in_git: false }.git_hint(&mut next);
        assert_eq!(next, ["git init"]);
        next.clear();
        Workspace { root: ws, in_git: true }.git_hint(&mut next);
        assert!(next.is_empty());
    }
}
