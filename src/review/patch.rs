//! The patch: kept changes applied in memory, a unified diff with notes, checked with
//! copyholder's own `apply` on a copy, and written under the next free name (FR-009).

use std::fmt::Write as _;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use super::checks::{Checked, Verdict};
use crate::error::Error;
use crate::patch::apply::ApplyOptions;

/// Applies the kept changes to `doc`. Changes must not overlap (the checks ensure it).
#[must_use]
pub fn apply(doc: &str, kept: &[&Checked]) -> String {
    let lines: Vec<&str> = doc.lines().collect();
    let mut edits: Vec<(usize, usize, &str)> =
        kept.iter().filter_map(|c| c.lines.map(|(s, n)| (s, n, c.change.replace.as_str()))).collect();
    edits.sort_by_key(|e| e.0);
    let mut out: Vec<&str> = Vec::new();
    let mut at = 0;
    for (start, len, replace) in edits {
        out.extend(&lines[at..start]);
        out.extend(replace.lines());
        at = start + len;
    }
    out.extend(&lines[at..]);
    let mut text = out.join("\n");
    if doc.ends_with('\n') && !text.is_empty() {
        text.push('\n');
    }
    text
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The source as shown to the developer: `file:line`, plus any flag.
#[must_use]
pub fn source_label(c: &Checked) -> String {
    match &c.verdict {
        Verdict::Kept { reworded_bank_item, cited: (path, line) } => {
            let file = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let flag = if *reworded_bank_item { ", reworded bank item" } else { "" };
            format!("source {file}:{line}{flag}")
        }
        Verdict::Dropped { .. } => String::new(),
    }
}

/// The patch text: notes, then the unified diff of `file`.
#[must_use]
pub fn build(file: &str, label: &str, old: &str, new: &str, kept: &[&Checked]) -> String {
    let mut out = format!("copyholder review of {file}: {label}\n");
    for (i, c) in kept.iter().enumerate() {
        let line = c.line().unwrap_or_default();
        let _ = writeln!(out, "{}. line {line}, {}. Reason: {}", i + 1, source_label(c), one_line(&c.change.reason));
    }
    out.push('\n');
    let diff = similar::TextDiff::from_lines(old, new);
    let _ = write!(out, "{}", diff.unified_diff().context_radius(3).header(&format!("a/{file}"), &format!("b/{file}")));
    out
}

/// Applies `patch` with copyholder's own `apply` to a copy of `old` named `file`, and checks
/// the result is `new` (specs/004-view-apply research R6).
///
/// # Errors
/// [`Error::PatchCheck`], or [`Error::Write`] for the temporary copy.
pub fn check(file: &str, old: &str, new: &str, patch: &str) -> Result<(), Error> {
    let write = |source| Error::Write { path: PathBuf::from(file), source };
    let dir = tempfile::tempdir().map_err(write)?;
    std::fs::write(dir.path().join(file), old).map_err(write)?;
    let fail = |message: String| Error::PatchCheck { path: file.into(), message };
    let options = ApplyOptions { directory: Some(dir.path().to_path_buf()), ..ApplyOptions::default() };
    crate::patch::apply::apply(patch, "the review patch", &options).map_err(|e| fail(e.to_string()))?;
    let applied = std::fs::read_to_string(dir.path().join(file)).map_err(|e| fail(e.to_string()))?;
    if applied == new { Ok(()) } else { Err(fail("applying it gives different text".into())) }
}

/// Writes `patch` beside `document` as `<stem>.<suffix>.patch`, or the lowest free
/// `<stem>.<suffix>-N.patch`, never replacing a file.
///
/// # Errors
/// [`Error::Write`].
pub fn write(document: &Path, patch: &str, suffix: &str) -> Result<PathBuf, Error> {
    let dir = document.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stem = document.file_stem().map_or_else(|| "document".into(), |s| s.to_string_lossy().into_owned());
    let fail = |at: &Path, source| Error::Write { path: at.to_path_buf(), source };
    for n in 1.. {
        let name = if n == 1 { format!("{stem}.{suffix}.patch") } else { format!("{stem}.{suffix}-{n}.patch") };
        let target = dir.join(name);
        if target.symlink_metadata().is_ok() {
            continue;
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| fail(&target, e))?;
        tmp.write_all(patch.as_bytes()).map_err(|e| fail(&target, e))?;
        match tmp.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(fail(&target, e.error)),
        }
    }
    unreachable!("an unbounded range always yields a free name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::checks::tests::change;
    use crate::review::sources::SourceKind;

    fn kept(start: usize, len: usize, find: &str, replace: &str, reworded: bool) -> Checked {
        Checked {
            change: change(find, replace, Some(SourceKind::Bank), "bullets.markdown", "q"),
            verdict: Verdict::Kept { reworded_bank_item: reworded, cited: ("bank/bullets.markdown".into(), 7) },
            lines: Some((start, len)),
        }
    }

    const DOC: &str = "# A\n\n- one\n- two\n- three\n";

    #[test]
    fn applies_replacements_and_deletions_in_order() {
        let a = kept(4, 1, "- three\n", "- THREE\n- four\n", false);
        let b = kept(2, 1, "- one\n", "", false);
        assert_eq!(apply(DOC, &[&a, &b]), "# A\n\n- two\n- THREE\n- four\n");
        assert_eq!(apply("x", &[&kept(0, 1, "x", "y", false)]), "y", "no newline added");
        assert_eq!(apply("x\n", &[&kept(0, 1, "x\n", "", false)]), "");
    }

    #[test]
    fn the_patch_has_notes_and_applies() {
        let c = kept(3, 1, "- two\n", "- TWO\n", true);
        let new = apply(DOC, &[&c]);
        let patch = build("resume.markdown", "ollama qwen", DOC, &new, &[&c]);
        assert!(
            patch.starts_with(
                "copyholder review of resume.markdown: ollama qwen\n1. line 4, source bullets.markdown:7, reworded bank item. Reason: r\n\n--- a/resume.markdown\n+++ b/resume.markdown\n"
            ),
            "{patch}"
        );
        check("resume.markdown", DOC, &new, &patch).unwrap();
        let e = check("resume.markdown", "something else\n", &new, &patch).unwrap_err();
        assert!(matches!(e, Error::PatchCheck { .. }), "{e}");
        let e = check("resume.markdown", DOC, "other\n", &patch).unwrap_err();
        assert!(e.to_string().contains("different text"), "{e}");
    }

    #[test]
    fn never_overwrites_an_earlier_patch_or_the_document() {
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("resume.markdown");
        std::fs::write(&doc, DOC).unwrap();
        let first = write(&doc, "p1", "review").unwrap();
        let second = write(&doc, "p2", "review").unwrap();
        std::fs::remove_file(&first).unwrap();
        std::fs::write(dir.path().join("resume.review-3.patch"), "mine").unwrap();
        let third = write(&doc, "p3", "review").unwrap();
        let fourth = write(&doc, "p4", "review").unwrap();
        assert_eq!(second.file_name().unwrap(), "resume.review-2.patch");
        assert_eq!(third.file_name().unwrap(), "resume.review.patch", "the lowest free name");
        assert_eq!(fourth.file_name().unwrap(), "resume.review-4.patch");
        assert_eq!(write(&doc, "b", "bank").unwrap().file_name().unwrap(), "resume.bank.patch", "bank and review names don't collide");
        assert_eq!(std::fs::read_to_string(dir.path().join("resume.review-3.patch")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), DOC);
        let e = write(&dir.path().join("missing/x.markdown"), "p", "review").unwrap_err();
        assert!(matches!(e, Error::Write { .. }));
        let dropped = Checked { verdict: Verdict::Dropped { reason: "x".into() }, ..kept(0, 1, "a", "b", false) };
        assert_eq!(source_label(&dropped), "");
    }
}
