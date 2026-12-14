//! The bank as the kept changes leave it, the patch, and its check (specs/005-bank-backport
//! research R6).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::answer::{BankChange, BankFile, Kind};
use crate::error::Error;
use crate::patch::apply::{ApplyOptions, apply as apply_patch};

/// Each target file's text, or `None` if it doesn't exist.
pub type Texts = BTreeMap<BankFile, Option<String>>;

/// The heading text and level of a markdown heading line.
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.len() - line.trim_start_matches('#').len();
    (level > 0 && line[level..].starts_with(' ')).then(|| (level, line[level..].trim()))
}

fn is_never_use(line: &str) -> bool {
    heading(line).is_some_and(|(_, t)| t.eq_ignore_ascii_case("NEVER USE"))
}

/// The index of the NEVER USE heading, or the number of lines.
fn never_use_at(lines: &[String]) -> usize {
    lines.iter().position(|l| is_never_use(l)).unwrap_or(lines.len())
}

/// The lines of `text` before its NEVER USE section that are items (not headings or blank).
#[must_use]
pub fn items(text: &str) -> Vec<&str> {
    text.lines().take_while(|l| !is_never_use(l)).filter(|l| !l.trim().is_empty() && heading(l).is_none()).collect()
}

/// How many lines before the NEVER USE section equal `item` (ignoring trailing spaces).
#[must_use]
pub fn count_item(text: &str, item: &str) -> usize {
    text.lines().take_while(|l| !is_never_use(l)).filter(|l| l.trim_end() == item.trim_end()).count()
}

/// The section `name` names, as (first line after its heading, end), before NEVER USE.
/// `""` is the top section, after the `#` title.
fn section(lines: &[String], name: &str) -> Option<(usize, usize)> {
    let limit = never_use_at(lines);
    let (start, level) = if name.trim().is_empty() {
        let title = lines[..limit].iter().position(|l| heading(l).is_some_and(|(lv, _)| lv == 1));
        (title.map_or(0, |t| t + 1), 0)
    } else {
        let at = lines[..limit].iter().position(|l| heading(l).is_some_and(|(_, t)| t.eq_ignore_ascii_case(name.trim())))?;
        (at + 1, heading(&lines[at]).map_or(1, |(lv, _)| lv))
    };
    let end = lines[start..limit]
        .iter()
        .position(|l| heading(l).is_some_and(|(lv, _)| level == 0 || lv <= level))
        .map_or(limit, |i| start + i);
    Some((start, end))
}

/// Whether `text` (or a missing file) has the heading `name`.
#[must_use]
pub fn has_heading(text: Option<&str>, name: &str) -> bool {
    name.trim().is_empty() || text.is_some_and(|t| section(&t.lines().map(String::from).collect::<Vec<_>>(), name).is_some())
}

/// Inserts `line` at `at`, then keeps a blank line before a heading that follows it.
fn insert(lines: &mut Vec<String>, at: usize, new: &[String]) {
    for (i, l) in new.iter().enumerate() {
        lines.insert(at + i, l.clone());
    }
    let after = at + new.len();
    if lines.get(after).is_some_and(|l| heading(l).is_some()) {
        lines.insert(after, String::new());
    }
}

fn add(lines: &mut Vec<String>, change: &BankChange) {
    if let Some((start, end)) = section(lines, &change.heading) {
        match (start..end).rev().find(|&i| !lines[i].trim().is_empty()) {
            Some(last) => insert(lines, last + 1, std::slice::from_ref(&change.line)),
            None => insert(lines, start, &[String::new(), change.line.clone()]),
        }
    } else {
        let at = never_use_at(lines);
        let mut new = Vec::new();
        if at > 0 && !lines[at - 1].trim().is_empty() {
            new.push(String::new());
        }
        new.extend([format!("## {}", change.heading.trim()), String::new(), change.line.clone()]);
        insert(lines, at, &new);
    }
}

/// The new text of every file a kept change touches. Changes must already be checked.
#[must_use]
pub fn apply(texts: &Texts, kept: &[&BankChange]) -> BTreeMap<BankFile, String> {
    let mut out: BTreeMap<BankFile, Vec<String>> = BTreeMap::new();
    for change in kept {
        let lines = out.entry(change.file).or_insert_with(|| match texts.get(&change.file).cloned().flatten() {
            Some(text) => text.lines().map(String::from).collect(),
            None => vec![format!("# {}", change.file.title()), String::new(), "## NEVER USE".into()],
        });
        match change.kind {
            Kind::Rewrite => {
                let limit = never_use_at(lines);
                if let Some(i) = lines[..limit].iter().position(|l| l.trim_end() == change.replaces.trim_end()) {
                    lines[i].clone_from(&change.line);
                }
            }
            Kind::New => add(lines, change),
        }
    }
    out.into_iter().map(|(f, lines)| (f, lines.join("\n") + "\n")).collect()
}

/// One unified diff per changed file, with paths under `bank/` (`/dev/null` for a new file).
#[must_use]
pub fn diff(texts: &Texts, new: &BTreeMap<BankFile, String>) -> String {
    let mut out = String::new();
    for (file, text) in new {
        let old = texts.get(file).cloned().flatten();
        let path = format!("bank/{}", file.file_name());
        let from = if old.is_some() { format!("a/{path}") } else { "/dev/null".into() };
        let old = old.unwrap_or_default();
        let d = similar::TextDiff::from_lines(old.as_str(), text.as_str());
        let _ = write!(out, "{}", d.unified_diff().context_radius(3).header(&from, &format!("b/{path}")));
    }
    out
}

/// Applies `patch` with copyholder's own `apply` to a copy of the touched files, and checks each
/// result is the expected text.
///
/// # Errors
/// [`Error::PatchCheck`], or [`Error::Write`] for the temporary copy.
pub fn check(texts: &Texts, patch: &str, expected: &BTreeMap<BankFile, String>) -> Result<(), Error> {
    let write = |source| Error::Write { path: "bank".into(), source };
    let dir = tempfile::tempdir().map_err(write)?;
    std::fs::create_dir(dir.path().join("bank")).map_err(write)?;
    for (file, text) in texts {
        if let Some(text) = text {
            std::fs::write(dir.path().join("bank").join(file.file_name()), text).map_err(write)?;
        }
    }
    let fail = |message: String| Error::PatchCheck { path: "bank".into(), message };
    let options = ApplyOptions { directory: Some(dir.path().to_path_buf()), ..ApplyOptions::default() };
    apply_patch(patch, "the bank patch", &options).map_err(|e| fail(e.to_string()))?;
    for (file, text) in expected {
        let got = std::fs::read_to_string(dir.path().join("bank").join(file.file_name())).map_err(|e| fail(e.to_string()))?;
        if &got != text {
            return Err(fail(format!("applying it gives different text in bank/{}", file.file_name())));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn change(file: BankFile, heading: &str, kind: Kind, replaces: &str, line: &str) -> BankChange {
        BankChange {
            file,
            heading: heading.into(),
            kind,
            replaces: replaces.into(),
            line: line.into(),
            candidate: 1,
            quote: "q".into(),
            reason: "r".into(),
        }
    }

    const BULLETS: &str = "# Bullets\n\n- Top item.\n\n## Qux Corp\n\n- Built the ledger.\n\n## Bar Inc\n\n- Ran the batch.\n\n## NEVER USE\n\n- rockstar\n";

    fn texts(file: BankFile, text: Option<&str>) -> Texts {
        BTreeMap::from([(file, text.map(String::from))])
    }

    fn one(text: Option<&str>, c: &BankChange) -> String {
        apply(&texts(c.file, text), &[c]).remove(&c.file).unwrap()
    }

    /// Checks the patch with copyholder's apply and, where git is installed, `git apply --check`
    /// from a copy of the workspace root (SC-002).
    fn applies(t: &Texts, c: &[&BankChange]) {
        let new = apply(t, c);
        let patch = diff(t, &new);
        check(t, &patch, &new).unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("bank")).unwrap();
        for (f, text) in t {
            if let Some(text) = text {
                std::fs::write(dir.path().join("bank").join(f.file_name()), text).unwrap();
            }
        }
        std::fs::write(dir.path().join("p.patch"), &patch).unwrap();
        if let Ok(out) = std::process::Command::new("git")
            .args(["apply", "--check", "p.patch"])
            .current_dir(dir.path())
            .env("GIT_CEILING_DIRECTORIES", dir.path())
            .output()
        {
            assert!(out.status.success(), "{}\n{patch}", String::from_utf8_lossy(&out.stderr));
        }
    }

    #[test]
    fn a_new_bullet_goes_at_the_end_of_its_heading() {
        let c = change(BankFile::Bullets, "qux corp", Kind::New, "", "- Cut p99 latency.");
        assert!(one(Some(BULLETS), &c).contains("## Qux Corp\n\n- Built the ledger.\n- Cut p99 latency.\n\n## Bar Inc"));
        applies(&texts(BankFile::Bullets, Some(BULLETS)), &[&c]);
    }

    #[test]
    fn the_top_section_is_after_the_title() {
        let c = change(BankFile::Bullets, "", Kind::New, "", "- Another top item.");
        assert!(one(Some(BULLETS), &c).starts_with("# Bullets\n\n- Top item.\n- Another top item.\n\n## Qux Corp"));
    }

    #[test]
    fn a_missing_heading_goes_before_never_use() {
        let c = change(BankFile::Bullets, "Corge Systems", Kind::New, "", "- Shipped it.");
        let out = one(Some(BULLETS), &c);
        assert!(out.contains("- Ran the batch.\n\n## Corge Systems\n\n- Shipped it.\n\n## NEVER USE\n"), "{out}");
        applies(&texts(BankFile::Bullets, Some(BULLETS)), &[&c]);
    }

    #[test]
    fn a_file_without_never_use_gets_the_heading_at_the_end() {
        let c = change(BankFile::Profiles, "Backend", Kind::New, "", "- Engineer.");
        assert_eq!(one(Some("# Profiles\n\n- One.\n"), &c), "# Profiles\n\n- One.\n\n## Backend\n\n- Engineer.\n");
    }

    #[test]
    fn a_missing_file_is_created() {
        let c = change(BankFile::EmailTemplates, "", Kind::New, "", "- Thanks for your time.");
        assert_eq!(one(None, &c), "# Email Templates\n\n- Thanks for your time.\n\n## NEVER USE\n");
        let t = texts(BankFile::EmailTemplates, None);
        assert!(diff(&t, &apply(&t, &[&c])).starts_with("--- /dev/null\n+++ b/bank/email-templates.markdown\n"));
        applies(&t, &[&c]);
    }

    #[test]
    fn a_rewrite_replaces_in_place_and_never_touches_never_use() {
        let c = change(BankFile::Bullets, "Qux Corp", Kind::Rewrite, "- Built the ledger.", "- Built the double-entry ledger.");
        let out = one(Some(BULLETS), &c);
        assert!(out.contains("## Qux Corp\n\n- Built the double-entry ledger.\n\n## Bar Inc"), "{out}");
        assert_eq!(out.matches("ledger").count(), 1);
        let t = texts(BankFile::Bullets, Some(BULLETS));
        let patch = diff(&t, &apply(&t, &[&c]));
        assert!(patch.starts_with("--- a/bank/bullets.markdown\n+++ b/bank/bullets.markdown\n"), "{patch}");
        applies(&t, &[&c]);
        let n = change(BankFile::Bullets, "", Kind::Rewrite, "- rockstar", "- x");
        assert_eq!(one(Some(BULLETS), &n), BULLETS, "a NEVER USE item is never a target");
    }

    #[test]
    fn items_and_headings_skip_never_use() {
        assert_eq!(items(BULLETS), ["- Top item.", "- Built the ledger.", "- Ran the batch."]);
        assert_eq!(count_item(BULLETS, "- Built the ledger.  "), 1);
        assert_eq!(count_item(BULLETS, "- rockstar"), 0);
        assert!(has_heading(Some(BULLETS), "QUX CORP") && has_heading(None, ""));
        assert!(!has_heading(Some(BULLETS), "NEVER USE") && !has_heading(None, "Qux"));
    }

    #[test]
    fn several_changes_in_two_files_make_one_patch() {
        let a = change(BankFile::Bullets, "Bar Inc", Kind::New, "", "- Wrote tests.");
        let b = change(BankFile::Profiles, "", Kind::New, "", "- Engineer.");
        let t = BTreeMap::from([(BankFile::Bullets, Some(BULLETS.to_string())), (BankFile::Profiles, Some("# Profiles\n\n## NEVER USE\n".to_string()))]);
        let new = apply(&t, &[&a, &b]);
        assert_eq!(new.len(), 2);
        applies(&t, &[&a, &b]);
        let e = check(&t, "--- a/bank/bullets.markdown\n+++ b/bank/bullets.markdown\n@@ -1 +1 @@\n-nope\n+x\n", &new).unwrap_err();
        assert!(matches!(e, Error::PatchCheck { .. }), "{e}");
    }
}
