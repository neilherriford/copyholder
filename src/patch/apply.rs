//! Applying a unified diff, ported from bodge's `apply.rs`, with an all-or-nothing commit
//! (specs/004-view-apply data-model.md "Apply lifecycle").

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use diffy::patch_set::{FileOperation, ParseOptions, PatchKind, PatchSet};

use crate::error::Error;

/// How to apply (data-model.md `ApplyOptions`).
#[derive(Debug, Clone)]
pub struct ApplyOptions {
    /// Leading path components to strip from the names in the patch.
    pub strip: usize,
    /// Report what would change; write nothing.
    pub check: bool,
    /// Apply the patch in reverse.
    pub reverse: bool,
    /// Resolve names relative to this folder instead of the current one.
    pub directory: Option<PathBuf>,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        Self { strip: 1, check: false, reverse: false, directory: None }
    }
}

#[derive(Debug, PartialEq)]
enum Target {
    Create(String),
    Delete(String),
    Modify { original: String, modified: String },
    Rename { from: String, to: String },
    Copy { from: String, to: String },
}

/// What happened, or would happen, to one file (data-model.md `Step`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Patched(String),
    Created(String),
    Deleted(String),
    Renamed(String, String),
    Copied(String, String),
}

/// The files as they will be after the patch, kept in memory until the commit.
struct Workspace {
    base: PathBuf,
    pending: BTreeMap<PathBuf, Option<String>>,
}

impl Workspace {
    fn new(base: PathBuf) -> Workspace {
        Workspace { base, pending: BTreeMap::new() }
    }

    fn exists(&self, path: &Path) -> bool {
        match self.pending.get(path) {
            Some(state) => state.is_some(),
            None => self.base.join(path).is_file(),
        }
    }

    fn read(&self, path: &Path) -> Result<String, Error> {
        let missing = || Error::NoSuchFile { file: path.display().to_string() };
        match self.pending.get(path) {
            Some(Some(contents)) => Ok(contents.clone()),
            Some(None) => Err(missing()),
            None => {
                let full_path = self.base.join(path);
                if !full_path.is_file() {
                    return Err(missing());
                }
                std::fs::read_to_string(&full_path)
                    .map_err(|source| Error::PatchRead { path: path.display().to_string(), source })
            }
        }
    }

    fn set(&mut self, path: PathBuf, contents: String) {
        self.pending.insert(path, Some(contents));
    }

    fn remove(&mut self, path: PathBuf) {
        self.pending.insert(path, None);
    }
}

fn safe_path(text: &str) -> Result<PathBuf, Error> {
    let path = PathBuf::from(text);
    let is_unsafe = text.is_empty()
        || path.is_absolute()
        || path.components().any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)));
    if is_unsafe { Err(Error::UnsafePath { file: text.to_string() }) } else { Ok(path) }
}

fn resolve_target(operation: &FileOperation<'_, str>, strip: usize, reverse: bool) -> Result<Target, Error> {
    let target = match operation.strip_prefix(strip) {
        FileOperation::Create(path) => Target::Create(path.into_owned()),
        FileOperation::Delete(path) => Target::Delete(path.into_owned()),
        FileOperation::Modify { original, modified } => {
            Target::Modify { original: original.into_owned(), modified: modified.into_owned() }
        }
        FileOperation::Rename { from, to } => Target::Rename { from: from.into_owned(), to: to.into_owned() },
        FileOperation::Copy { from, to } => Target::Copy { from: from.into_owned(), to: to.into_owned() },
    };
    if !reverse {
        return Ok(target);
    }
    match target {
        Target::Create(path) => Ok(Target::Delete(path)),
        Target::Delete(path) => Ok(Target::Create(path)),
        Target::Modify { original, modified } => Ok(Target::Modify { original: modified, modified: original }),
        Target::Rename { from, to } => Ok(Target::Rename { from: to, to: from }),
        Target::Copy { to, .. } => Err(Error::ReverseCopy { file: to }),
    }
}

/// Applies `patch` to `base`. On failure, names the hunk's line, and whether the patch looks
/// already applied: its reverse fits (research R5).
fn apply_text(base: &str, patch: &diffy::Patch<'_, str>, label: &str) -> Result<String, Error> {
    diffy::apply(base, patch).map_err(|error| {
        let number: usize = error.to_string().rsplit('#').next().and_then(|n| n.parse().ok()).unwrap_or(1);
        let line = patch.hunks().get(number.saturating_sub(1)).map_or(0, |h| h.old_range().start());
        let already_applied = !base.is_empty() && diffy::apply(base, &patch.reverse()).is_ok();
        Error::HunkFailed { file: label.to_string(), line, already_applied }
    })
}

fn plan_target(target: Target, hunks: &diffy::Patch<'_, str>, workspace: &mut Workspace) -> Result<Step, Error> {
    let taken = |name: &str| Error::AlreadyExists { file: name.to_string() };
    match target {
        Target::Create(text) => {
            let path = safe_path(&text)?;
            if workspace.exists(&path) {
                return Err(taken(&text));
            }
            let contents = apply_text("", hunks, &text)?;
            workspace.set(path, contents);
            Ok(Step::Created(text))
        }
        Target::Delete(text) => {
            let path = safe_path(&text)?;
            let remaining = apply_text(&workspace.read(&path)?, hunks, &text)?;
            if !remaining.is_empty() {
                return Err(Error::HunkFailed { file: text, line: 1, already_applied: false });
            }
            workspace.remove(path);
            Ok(Step::Deleted(text))
        }
        Target::Modify { original, modified } => {
            let original_path = safe_path(&original)?;
            let modified_path = safe_path(&modified)?;
            let (text, path) = if original == modified || workspace.exists(&original_path) {
                (original, original_path)
            } else {
                (modified, modified_path)
            };
            let contents = apply_text(&workspace.read(&path)?, hunks, &text)?;
            workspace.set(path, contents);
            Ok(Step::Patched(text))
        }
        Target::Rename { from, to } => {
            let from_path = safe_path(&from)?;
            let to_path = safe_path(&to)?;
            if workspace.exists(&to_path) {
                return Err(taken(&to));
            }
            let contents = apply_text(&workspace.read(&from_path)?, hunks, &from)?;
            workspace.remove(from_path);
            workspace.set(to_path, contents);
            Ok(Step::Renamed(from, to))
        }
        Target::Copy { from, to } => {
            let from_path = safe_path(&from)?;
            let to_path = safe_path(&to)?;
            if workspace.exists(&to_path) {
                return Err(taken(&to));
            }
            let contents = apply_text(&workspace.read(&from_path)?, hunks, &from)?;
            workspace.set(to_path, contents);
            Ok(Step::Copied(from, to))
        }
    }
}

fn plan(patch_text: &str, label: &str, options: &ApplyOptions, workspace: &mut Workspace) -> Result<Vec<Step>, Error> {
    let not_a_patch = |reason: String| Error::NotAPatch { path: label.to_string(), reason };
    if patch_text.trim().is_empty() {
        return Err(not_a_patch("it is empty".into()));
    }
    let parse_options =
        if patch_text.lines().any(|line| line.starts_with("diff --git ")) { ParseOptions::gitdiff() } else { ParseOptions::unidiff() };

    let mut steps = Vec::new();
    let mut failures = Vec::new();
    let mut found_any = false;
    for parsed in PatchSet::parse(patch_text, parse_options) {
        found_any = true;
        let file_patch = match parsed {
            Ok(file_patch) => file_patch,
            Err(error) => {
                failures.push(not_a_patch(error.to_string()));
                break;
            }
        };
        let PatchKind::Text(text_patch) = file_patch.patch() else {
            let name = match file_patch.operation().strip_prefix(options.strip) {
                FileOperation::Create(p) | FileOperation::Delete(p) => p.into_owned(),
                FileOperation::Modify { modified: p, .. } | FileOperation::Rename { to: p, .. } | FileOperation::Copy { to: p, .. } => {
                    p.into_owned()
                }
            };
            failures.push(Error::BinaryPatch { file: name });
            continue;
        };
        let target = match resolve_target(file_patch.operation(), options.strip, options.reverse) {
            Ok(target) => target,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let reversed;
        let patch_to_apply = if options.reverse {
            reversed = text_patch.reverse();
            &reversed
        } else {
            text_patch
        };
        match plan_target(target, patch_to_apply, workspace) {
            Ok(step) => steps.push(step),
            Err(error) => failures.push(error),
        }
    }
    if !found_any {
        failures.push(not_a_patch("no file changes found".into()));
    }
    match failures.len() {
        0 => Ok(steps),
        1 => Err(failures.remove(0)),
        _ => Err(Error::Apply { failures }),
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    parent.join(format!(".{name}.copyholder-{}.tmp", std::process::id()))
}

/// Writes `contents` beside `path`, with `path`'s permissions if it exists.
fn write_temporary(path: &Path, contents: &str) -> std::io::Result<PathBuf> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = temporary_path(path);
    let written = std::fs::write(&temporary, contents).and_then(|()| match std::fs::metadata(path) {
        Ok(metadata) => std::fs::set_permissions(&temporary, metadata.permissions()),
        Err(_) => Ok(()),
    });
    match written {
        Ok(()) => Ok(temporary),
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// Every new text goes to a temporary file first; only when all are written are they renamed
/// into place, then deleted files are removed (FR-006).
fn commit(workspace: &Workspace) -> Result<(), Error> {
    let shown = |path: &Path| path.display().to_string();
    let mut staged: Vec<(PathBuf, PathBuf, &Path)> = Vec::new();
    for (path, state) in &workspace.pending {
        let Some(contents) = state else { continue };
        let target = workspace.base.join(path);
        match write_temporary(&target, contents) {
            Ok(temporary) => staged.push((temporary, target, path)),
            Err(source) => {
                for (temporary, _, _) in &staged {
                    let _ = std::fs::remove_file(temporary);
                }
                return Err(Error::PatchWrite { file: shown(path), source, replaced: vec![] });
            }
        }
    }
    let mut replaced = Vec::new();
    for (index, (temporary, target, path)) in staged.iter().enumerate() {
        if let Err(source) = std::fs::rename(temporary, target) {
            for (rest, _, _) in &staged[index..] {
                let _ = std::fs::remove_file(rest);
            }
            return Err(Error::PatchWrite { file: shown(path), source, replaced });
        }
        replaced.push(shown(path));
    }
    for (path, state) in &workspace.pending {
        let full_path = workspace.base.join(path);
        if state.is_none() && full_path.exists() {
            std::fs::remove_file(&full_path)
                .map_err(|source| Error::PatchWrite { file: shown(path), source, replaced: replaced.clone() })?;
        }
    }
    Ok(())
}

/// The line `apply` prints for a step: past tense, or `would …` with `--check`.
#[must_use]
pub fn describe(step: &Step, check: bool) -> String {
    let (past, future, subject) = match step {
        Step::Patched(path) => ("patched", "patch", path.clone()),
        Step::Created(path) => ("created", "create", path.clone()),
        Step::Deleted(path) => ("deleted", "delete", path.clone()),
        Step::Renamed(from, to) => ("renamed", "rename", format!("{from} -> {to}")),
        Step::Copied(from, to) => ("copied", "copy", format!("{from} -> {to}")),
    };
    if check { format!("would {future} {subject}") } else { format!("{past} {subject}") }
}

/// Applies every file of `patch_text`, or nothing. `label` names the patch in errors.
///
/// # Errors
/// Any error of contracts/cli.md "Errors"; several failures come as [`Error::Apply`].
pub fn apply(patch_text: &str, label: &str, options: &ApplyOptions) -> Result<Vec<Step>, Error> {
    let mut workspace = Workspace::new(options.directory.clone().unwrap_or_else(|| PathBuf::from(".")));
    let steps = plan(patch_text, label, options, &mut workspace)?;
    if !options.check {
        commit(&workspace)?;
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TemporaryDirectory {
        _dir: tempfile::TempDir,
        path: PathBuf,
    }

    /// bodge's tests call `execute`, which reports steps or a message; this keeps them as written.
    fn execute(patch: &str, options: &ApplyOptions) -> Result<Vec<String>, String> {
        apply(patch, "p.patch", options)
            .map(|steps| steps.iter().map(|s| describe(s, options.check)).collect())
            .map_err(|e| e.to_string())
    }

    impl TemporaryDirectory {
        fn new() -> TemporaryDirectory {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().to_path_buf();
            TemporaryDirectory { _dir: dir, path }
        }

        fn write(&self, name: &str, contents: &str) {
            let full_path = self.path.join(name);
            std::fs::create_dir_all(full_path.parent().unwrap()).unwrap();
            std::fs::write(full_path, contents).unwrap();
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.path.join(name)).unwrap()
        }

        fn exists(&self, name: &str) -> bool {
            self.path.join(name).exists()
        }

        fn arguments(&self) -> ApplyOptions {
            ApplyOptions { directory: Some(self.path.clone()), ..ApplyOptions::default() }
        }
    }

    const MODIFY_PATCH: &str =
        "--- a/f.md\n+++ b/f.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";

    #[test]
    fn applies_a_modification() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo\nthree\n");
        let report = execute(MODIFY_PATCH, &directory.arguments()).unwrap();
        assert_eq!(directory.read("f.md"), "one\nTWO\nthree\n");
        assert_eq!(report, vec!["patched f.md"]);
    }

    #[test]
    fn check_reports_without_writing() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo\nthree\n");
        let mut arguments = directory.arguments();
        arguments.check = true;
        let report = execute(MODIFY_PATCH, &arguments).unwrap();
        assert_eq!(directory.read("f.md"), "one\ntwo\nthree\n");
        assert_eq!(report, vec!["would patch f.md"]);
    }

    #[test]
    fn reverse_undoes_a_patch() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\nTWO\nthree\n");
        let mut arguments = directory.arguments();
        arguments.reverse = true;
        execute(MODIFY_PATCH, &arguments).unwrap();
        assert_eq!(directory.read("f.md"), "one\ntwo\nthree\n");
    }

    #[test]
    fn mismatched_hunk_fails_and_writes_nothing() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "completely\ndifferent\ntext\n");
        let message = execute(MODIFY_PATCH, &directory.arguments()).unwrap_err();
        assert!(message.contains("f.md"), "{message}");
        assert!(message.contains("change at line 1 doesn't match"), "{message}");
        assert_eq!(directory.read("f.md"), "completely\ndifferent\ntext\n");
    }

    #[test]
    fn tolerates_line_number_drift() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "intro\nmore intro\none\ntwo\nthree\n");
        execute(MODIFY_PATCH, &directory.arguments()).unwrap();
        assert_eq!(
            directory.read("f.md"),
            "intro\nmore intro\none\nTWO\nthree\n"
        );
    }

    #[test]
    fn applies_several_hunks() {
        let directory = TemporaryDirectory::new();
        let original: String = (1..=30).flat_map(|number| ["line ".to_string(), number.to_string(), "\n".to_string()]).collect();
        directory.write("f.md", &original);
        let patch = "--- a/f.md\n+++ b/f.md\n@@ -2,3 +2,3 @@\n line 2\n-line 3\n+LINE 3\n line 4\n@@ -28,3 +28,3 @@\n line 28\n-line 29\n+LINE 29\n line 30\n";
        execute(patch, &directory.arguments()).unwrap();
        let result = directory.read("f.md");
        assert!(result.contains("LINE 3\n") && result.contains("LINE 29\n"));
        assert!(!result.contains("line 3\n") && !result.contains("line 29\n"));
    }

    #[test]
    fn applies_several_files_atomically_when_one_fails() {
        let directory = TemporaryDirectory::new();
        directory.write("a.md", "one\ntwo\nthree\n");
        directory.write("b.md", "nothing\nmatches\nhere\n");
        let patch = format!(
            "{}{}",
            "--- a/a.md\n+++ b/a.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n",
            "--- a/b.md\n+++ b/b.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n"
        );
        let message = execute(&patch, &directory.arguments()).unwrap_err();
        assert!(message.contains("b.md"), "{message}");
        assert_eq!(directory.read("a.md"), "one\ntwo\nthree\n");
    }

    #[test]
    fn applies_several_files() {
        let directory = TemporaryDirectory::new();
        directory.write("a.md", "one\ntwo\nthree\n");
        directory.write("b.md", "one\ntwo\nthree\n");
        let patch = format!(
            "{}{}",
            "--- a/a.md\n+++ b/a.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n",
            "--- a/b.md\n+++ b/b.md\n@@ -1,3 +1,3 @@\n one\n-two\n+2\n three\n"
        );
        let report = execute(&patch, &directory.arguments()).unwrap();
        assert_eq!(directory.read("a.md"), "one\nTWO\nthree\n");
        assert_eq!(directory.read("b.md"), "one\n2\nthree\n");
        assert_eq!(report, vec!["patched a.md", "patched b.md"]);
    }

    #[test]
    fn creates_a_missing_file_including_directories() {
        let directory = TemporaryDirectory::new();
        let patch = "--- /dev/null\n+++ b/notes/new.md\n@@ -0,0 +1,2 @@\n+first\n+second\n";
        let report = execute(patch, &directory.arguments()).unwrap();
        assert_eq!(directory.read("notes/new.md"), "first\nsecond\n");
        assert_eq!(report, vec!["created notes/new.md"]);
    }

    #[test]
    fn refuses_to_create_a_file_that_exists() {
        let directory = TemporaryDirectory::new();
        directory.write("new.md", "already here\n");
        let patch = "--- /dev/null\n+++ b/new.md\n@@ -0,0 +1 @@\n+first\n";
        let message = execute(patch, &directory.arguments()).unwrap_err();
        assert!(message.contains("already exists"), "{message}");
        assert_eq!(directory.read("new.md"), "already here\n");
    }

    #[test]
    fn check_creation_does_not_create() {
        let directory = TemporaryDirectory::new();
        let mut arguments = directory.arguments();
        arguments.check = true;
        let patch = "--- /dev/null\n+++ b/new.md\n@@ -0,0 +1 @@\n+first\n";
        let report = execute(patch, &arguments).unwrap();
        assert!(!directory.exists("new.md"));
        assert_eq!(report, vec!["would create new.md"]);
    }

    #[test]
    fn reversing_a_creation_deletes_the_file() {
        let directory = TemporaryDirectory::new();
        directory.write("new.md", "first\n");
        let mut arguments = directory.arguments();
        arguments.reverse = true;
        let patch = "--- /dev/null\n+++ b/new.md\n@@ -0,0 +1 @@\n+first\n";
        let report = execute(patch, &arguments).unwrap();
        assert!(!directory.exists("new.md"));
        assert_eq!(report, vec!["deleted new.md"]);
    }

    #[test]
    fn deletes_a_file() {
        let directory = TemporaryDirectory::new();
        directory.write("old.md", "bye\n");
        let patch = "--- a/old.md\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n";
        let report = execute(patch, &directory.arguments()).unwrap();
        assert!(!directory.exists("old.md"));
        assert_eq!(report, vec!["deleted old.md"]);
    }

    #[test]
    fn missing_target_is_an_error() {
        let directory = TemporaryDirectory::new();
        let message = execute(MODIFY_PATCH, &directory.arguments()).unwrap_err();
        assert!(message.contains("f.md: no such file"), "{message}");
    }

    #[test]
    fn strip_zero_uses_names_as_written() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo\nthree\n");
        let mut arguments = directory.arguments();
        arguments.strip = 0;
        let patch = "--- f.md\n+++ f.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";
        execute(patch, &arguments).unwrap();
        assert_eq!(directory.read("f.md"), "one\nTWO\nthree\n");
    }

    #[test]
    fn rejects_parent_directory_paths() {
        let directory = TemporaryDirectory::new();
        let patch = "--- /dev/null\n+++ b/../escape.md\n@@ -0,0 +1 @@\n+bad\n";
        let message = execute(patch, &directory.arguments()).unwrap_err();
        assert!(message.contains("unsafe path"), "{message}");
    }

    #[test]
    fn rejects_absolute_paths() {
        let directory = TemporaryDirectory::new();
        let mut arguments = directory.arguments();
        arguments.strip = 0;
        let patch = "--- /dev/null\n+++ /tmp/escape.md\n@@ -0,0 +1 @@\n+bad\n";
        let message = execute(patch, &arguments).unwrap_err();
        assert!(message.contains("unsafe path"), "{message}");
    }

    #[test]
    fn preserves_crlf_line_endings() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\r\ntwo\r\nthree\r\n");
        let patch = "--- a/f.md\n+++ b/f.md\n@@ -1,3 +1,3 @@\n one\r\n-two\r\n+TWO\r\n three\r\n";
        execute(patch, &directory.arguments()).unwrap();
        assert_eq!(directory.read("f.md"), "one\r\nTWO\r\nthree\r\n");
    }

    #[test]
    fn handles_a_missing_trailing_newline() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo");
        let patch = "--- a/f.md\n+++ b/f.md\n@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+TWO\n\\ No newline at end of file\n";
        execute(patch, &directory.arguments()).unwrap();
        assert_eq!(directory.read("f.md"), "one\nTWO");
    }

    #[test]
    fn empty_patch_is_an_error() {
        let directory = TemporaryDirectory::new();
        let message = execute("", &directory.arguments()).unwrap_err();
        assert!(message.contains("isn't a patch"), "{message}");
    }

    #[test]
    fn garbage_patch_is_an_error() {
        let directory = TemporaryDirectory::new();
        assert!(execute("this is not a patch\n", &directory.arguments()).is_err());
    }

    #[test]
    fn binary_patches_are_refused() {
        let directory = TemporaryDirectory::new();
        directory.write("img.png", "x");
        let patch = "diff --git a/img.png b/img.png\nindex 1..2 100644\nBinary files a/img.png and b/img.png differ\n";
        let message = execute(patch, &directory.arguments()).unwrap_err();
        assert!(message.contains("binary"), "{message}");
    }

    #[test]
    fn applies_a_git_style_patch_with_headers() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo\nthree\n");
        let patch =
            format!("diff --git a/f.md b/f.md\nindex 1111111..2222222 100644\n{MODIFY_PATCH}");
        execute(&patch, &directory.arguments()).unwrap();
        assert_eq!(directory.read("f.md"), "one\nTWO\nthree\n");
    }

    #[test]
    fn renames_a_file_with_changes() {
        let directory = TemporaryDirectory::new();
        directory.write("old.md", "one\ntwo\nthree\n");
        let patch = "diff --git a/old.md b/new.md\nsimilarity index 66%\nrename from old.md\nrename to new.md\n--- a/old.md\n+++ b/new.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";
        let report = execute(patch, &directory.arguments()).unwrap();
        assert!(!directory.exists("old.md"));
        assert_eq!(directory.read("new.md"), "one\nTWO\nthree\n");
        assert_eq!(report, vec!["renamed old.md -> new.md"]);
    }

    #[test]
    fn keeps_file_permissions() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let directory = TemporaryDirectory::new();
            directory.write("f.md", "one\ntwo\nthree\n");
            let full_path = directory.path.join("f.md");
            std::fs::set_permissions(&full_path, std::fs::Permissions::from_mode(0o751)).unwrap();
            execute(MODIFY_PATCH, &directory.arguments()).unwrap();
            let mode = std::fs::metadata(&full_path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o751);
        }
    }

    #[test]
    fn leaves_no_temporary_files_behind() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo\nthree\n");
        execute(MODIFY_PATCH, &directory.arguments()).unwrap();
        let names: Vec<String> = std::fs::read_dir(&directory.path)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["f.md"]);
    }

    #[test]
    fn safe_path_accepts_relative_paths() {
        assert_eq!(safe_path("a/b.md").unwrap(), PathBuf::from("a/b.md"));
    }

    #[test]
    fn safe_path_rejects_empty_paths() {
        assert!(safe_path("").is_err());
    }

    #[test]
    fn describe_uses_past_tense_unless_checking() {
        assert_eq!(describe(&Step::Patched("f".into()), false), "patched f");
        assert_eq!(describe(&Step::Patched("f".into()), true), "would patch f");
        assert_eq!(
            describe(&Step::Copied("a".into(), "b".into()), false),
            "copied a -> b"
        );
    }

    #[test]
    fn reversing_a_copy_is_unsupported() {
        let operation = FileOperation::Copy {
            from: "a".into(),
            to: "b".into(),
        };
        assert!(resolve_target(&operation, 0, true).is_err());
    }

    #[test]
    fn applying_twice_says_it_looks_already_applied() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo\nthree\n");
        apply(MODIFY_PATCH, "p", &directory.arguments()).unwrap();
        let e = apply(MODIFY_PATCH, "p", &directory.arguments()).unwrap_err();
        assert!(matches!(e, Error::HunkFailed { already_applied: true, .. }), "{e}");
        assert!(e.help().contains("-R"));
        assert_eq!(directory.read("f.md"), "one\nTWO\nthree\n");
    }

    #[test]
    fn a_change_that_does_not_fit_is_not_called_already_applied() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "other\n");
        let e = apply(MODIFY_PATCH, "p", &directory.arguments()).unwrap_err();
        assert!(matches!(e, Error::HunkFailed { already_applied: false, line: 1, .. }), "{e}");
    }

    #[test]
    fn every_failure_is_reported_and_nothing_written() {
        let directory = TemporaryDirectory::new();
        directory.write("a.md", "x\n");
        let patch = "--- a/a.md\n+++ b/a.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n--- a/b.md\n+++ b/b.md\n@@ -1 +1 @@\n-x\n+y\n";
        let e = apply(patch, "p", &directory.arguments()).unwrap_err();
        let Error::Apply { failures } = &e else { panic!("{e}") };
        assert_eq!(failures.len(), 2);
        assert!(e.to_string().contains("b.md: no such file"), "{e}");
        assert_eq!(directory.read("a.md"), "x\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_temporary_write_changes_no_file() {
        use std::os::unix::fs::PermissionsExt;
        let directory = TemporaryDirectory::new();
        directory.write("a.md", "one\ntwo\nthree\n");
        directory.write("locked/b.md", "one\ntwo\nthree\n");
        let locked = directory.path.join("locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let patch = format!("{MODIFY_PATCH}{}", MODIFY_PATCH.replace("f.md", "locked/b.md"));
        let patch = patch.replace("f.md", "a.md");
        let e = apply(&patch, "p", &directory.arguments()).unwrap_err();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(&e, Error::PatchWrite { replaced, .. } if replaced.is_empty()), "{e}");
        assert!(e.help().contains("no file was changed"));
        assert_eq!(directory.read("a.md"), "one\ntwo\nthree\n");
        let names: Vec<String> = std::fs::read_dir(&directory.path).unwrap().map(|d| d.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 2, "only a.md and locked/: {names:?}");
    }

    #[test]
    fn errors_name_the_patch_file_and_the_binary_file() {
        let directory = TemporaryDirectory::new();
        let e = apply("not a patch\n", "x.patch", &directory.arguments()).unwrap_err();
        assert!(e.to_string().starts_with("x.patch isn't a patch"), "{e}");
        let binary = "diff --git a/img.png b/img.png\nindex 1..2 100644\nBinary files a/img.png and b/img.png differ\n";
        assert_eq!(apply(binary, "p", &directory.arguments()).unwrap_err().to_string(), "img.png: binary patches aren't supported");
        let operation = FileOperation::Copy { from: "a".into(), to: "b".into() };
        assert!(matches!(resolve_target(&operation, 0, true), Err(Error::ReverseCopy { .. })));
    }

    #[test]
    fn copies_and_refuses_to_copy_over_a_file() {
        let directory = TemporaryDirectory::new();
        directory.write("a.md", "one\ntwo\nthree\n");
        let patch = "diff --git a/a.md b/c.md\nsimilarity index 66%\ncopy from a.md\ncopy to c.md\n--- a/a.md\n+++ b/c.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";
        assert_eq!(execute(patch, &directory.arguments()).unwrap(), ["copied a.md -> c.md"]);
        assert_eq!(directory.read("c.md"), "one\nTWO\nthree\n");
        assert_eq!(directory.read("a.md"), "one\ntwo\nthree\n");
        assert!(execute(patch, &directory.arguments()).unwrap_err().contains("c.md: already exists"));
    }

    #[test]
    fn reverses_a_rename_and_a_deletion() {
        let directory = TemporaryDirectory::new();
        directory.write("new.md", "one\nTWO\nthree\n");
        let mut arguments = directory.arguments();
        arguments.reverse = true;
        let rename = "diff --git a/old.md b/new.md\nsimilarity index 66%\nrename from old.md\nrename to new.md\n--- a/old.md\n+++ b/new.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";
        assert_eq!(execute(rename, &arguments).unwrap(), ["renamed new.md -> old.md"]);
        assert_eq!(directory.read("old.md"), "one\ntwo\nthree\n");
        let deletion = "--- a/gone.md\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n";
        assert_eq!(execute(deletion, &arguments).unwrap(), ["created gone.md"]);
        assert_eq!(directory.read("gone.md"), "bye\n");
    }

    #[test]
    fn a_rename_onto_an_existing_file_is_refused() {
        let directory = TemporaryDirectory::new();
        directory.write("old.md", "one\ntwo\nthree\n");
        directory.write("new.md", "mine\n");
        let rename = "diff --git a/old.md b/new.md\nsimilarity index 100%\nrename from old.md\nrename to new.md\n";
        assert!(execute(rename, &directory.arguments()).unwrap_err().contains("new.md: already exists"));
    }

    #[test]
    fn a_deletion_that_leaves_text_does_not_fit() {
        let directory = TemporaryDirectory::new();
        directory.write("old.md", "bye\nstay\n");
        let deletion = "--- a/old.md\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n";
        let e = apply(deletion, "p", &directory.arguments()).unwrap_err();
        assert!(matches!(e, Error::HunkFailed { .. }), "{e}");
        assert!(directory.exists("old.md"));
    }

    #[test]
    fn a_file_patched_twice_in_one_patch_sees_the_first_change() {
        let directory = TemporaryDirectory::new();
        directory.write("f.md", "one\ntwo\nthree\n");
        let second = "--- a/f.md\n+++ b/f.md\n@@ -1,3 +1,3 @@\n one\n-TWO\n+2\n three\n";
        let report = execute(&format!("{MODIFY_PATCH}{second}"), &directory.arguments()).unwrap();
        assert_eq!(report, ["patched f.md", "patched f.md"]);
        assert_eq!(directory.read("f.md"), "one\n2\nthree\n");
        let deleted_then_patched = format!("--- a/f.md\n+++ /dev/null\n@@ -1,3 +0,0 @@\n-one\n-2\n-three\n{MODIFY_PATCH}");
        assert!(execute(&deleted_then_patched, &directory.arguments()).unwrap_err().contains("f.md: no such file"));
    }

    #[test]
    fn a_modification_of_a_missing_original_uses_the_new_name() {
        let directory = TemporaryDirectory::new();
        directory.write("b.md", "one\ntwo\nthree\n");
        let patch = "--- a/a.md\n+++ b/b.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";
        assert_eq!(execute(patch, &directory.arguments()).unwrap(), ["patched b.md"]);
        let unsafe_patch = "--- a/x\n+++ b/../y\n@@ -1 +1 @@\n-a\n+b\n";
        assert!(execute(unsafe_patch, &directory.arguments()).unwrap_err().contains("unsafe path"));
    }
}
