//! Viewing and applying unified diffs, ported from bodge (the developer's MIT project).

pub mod align;
pub mod apply;
pub mod convert;
pub mod diff;
pub mod render;
pub mod select;
pub mod notes;

use std::io::{self, Read};

use crate::error::Error;

/// Reads a patch or file, or standard input for `-`.
///
/// # Errors
/// [`Error::PatchRead`] when it can't be read.
pub fn read_input(path: &str) -> Result<String, Error> {
    let mut text = String::new();
    let read = if path == "-" {
        io::stdin().read_to_string(&mut text).map(|_| ())
    } else {
        std::fs::read_to_string(path).map(|t| text = t)
    };
    read.map(|()| text).map_err(|source| Error::PatchRead { path: path.to_string(), source })
}

/// How `view` draws its output (data-model.md `ViewOptions`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ViewOptions {
    /// Unchanged characters kept on each side of a change; `None` keeps whole lines.
    pub context: Option<u64>,
    pub show_whitespace: bool,
    pub color: bool,
}

impl ViewOptions {
    fn render(&self, converted: &str, color: bool) -> String {
        let options = render::Options { context: self.context, show_whitespace: self.show_whitespace };
        render::render(converted, &options, color)
    }
}

/// Where `view` copies its output.
pub trait Clipboard {
    /// Copies `text`.
    ///
    /// # Errors
    /// When no clipboard is available.
    fn copy(&self, text: &str) -> io::Result<()>;
}

/// What `view` prints: review notes, if any, then each change block aligned by word.
#[must_use]
pub fn view_patch(patch: &str, options: &ViewOptions) -> String {
    view_patch_in(patch, options, options.color)
}

fn view_patch_in(patch: &str, options: &ViewOptions, color: bool) -> String {
    let (notes, rest) = notes::split(patch);
    let body = options.render(&convert::convert(rest), color);
    match notes {
        Some(n) => format!("{}\n\n{body}", n.text.trim_end_matches('\n')),
        None => body,
    }
}

/// What `view OLD NEW` prints: the differences between two texts, aligned by word.
#[must_use]
pub fn view_files(old: &str, new: &str, options: &ViewOptions) -> String {
    options.render(&compare(old, new), options.color)
}

fn compare(old: &str, new: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let mut out = String::new();
    for block in diff::change_blocks(&old_lines, &new_lines) {
        align::emit(&old_lines[block.old_start..block.old_end], &new_lines[block.new_start..block.new_end], &mut out);
    }
    out
}

/// An answer to `apply -i`'s question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// Decline this change and every one after it.
    Quit,
}

/// Where `apply -i` asks its questions.
pub trait Prompt {
    fn is_terminal(&self) -> bool;
    /// Shows a change block and asks whether to apply it.
    fn ask(&mut self, shown: &str) -> Answer;
}

/// One change block as `apply -i` shows it (contracts/cli.md).
#[must_use]
pub fn show_block(block: &select::ChangeBlock, number: usize, total: usize, options: &ViewOptions) -> String {
    let mut converted = format!(
        "@@ -{},{} +{},{} @@\n",
        block.old_start,
        block.removed.len(),
        block.old_start,
        block.added.len()
    );
    let removed: Vec<&str> = block.removed.iter().map(String::as_str).collect();
    let added: Vec<&str> = block.added.iter().map(String::as_str).collect();
    align::emit(&removed, &added, &mut converted);
    let note = block.note.as_ref().map(|n| format!("{n}\n\n")).unwrap_or_default();
    format!("change {number} of {total} in {}\n{note}{}", block.file, options.render(&converted, options.color))
}

/// `apply -i`: asks about each change block, then applies the accepted ones together.
/// `Ok(None)` when none was accepted, and nothing is written.
///
/// # Errors
/// [`Error::NeedsTerminal`] without a terminal, or any error of [`apply::apply`].
pub fn apply_interactive(
    patch: &str,
    label: &str,
    options: &apply::ApplyOptions,
    view: &ViewOptions,
    prompt: &mut dyn Prompt,
) -> Result<Option<Vec<apply::Step>>, Error> {
    if !prompt.is_terminal() {
        return Err(Error::NeedsTerminal);
    }
    let blocks = select::blocks(patch);
    let mut accepted = vec![false; blocks.len()];
    for (index, block) in blocks.iter().enumerate() {
        match prompt.ask(&show_block(block, index + 1, blocks.len(), view)) {
            Answer::Yes => accepted[index] = true,
            Answer::No => {}
            Answer::Quit => break,
        }
    }
    match select::reduce(patch, &accepted, options.reverse) {
        Some(reduced) => apply::apply(&reduced, label, options).map(Some),
        None => Ok(None),
    }
}

/// Copies the uncolored output unless it is empty; returns the note for stderr.
#[must_use]
pub fn copy_output(plain: &str, clipboard: &dyn Clipboard) -> Option<&'static str> {
    if plain.is_empty() {
        return None;
    }
    Some(match clipboard.copy(plain) {
        Ok(()) => "(copied to clipboard)",
        Err(_) => "(pbcopy unavailable; not copied)",
    })
}

/// The uncolored form of `view_patch`, for the clipboard.
#[must_use]
pub fn plain_patch(patch: &str, options: &ViewOptions) -> String {
    view_patch_in(patch, options, false)
}

/// The uncolored form of `view_files`, for the clipboard.
#[must_use]
pub fn plain_files(old: &str, new: &str, options: &ViewOptions) -> String {
    options.render(&compare(old, new), false)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A clipboard that records what it was given, or fails.
    pub struct FakeClipboard {
        pub copied: RefCell<Vec<String>>,
        pub works: bool,
    }

    impl Clipboard for FakeClipboard {
        fn copy(&self, text: &str) -> io::Result<()> {
            if !self.works {
                return Err(io::Error::other("no pbcopy"));
            }
            self.copied.borrow_mut().push(text.to_string());
            Ok(())
        }
    }

    const REVIEW: &str = "copyholder review of r.md: ollama m\n1. line 1, source b.md:1. Reason: r\n\
        --- a/r.md\n+++ b/r.md\n@@ -1 +1 @@\n-Led the API rewrite.\n+Led the idempotent API rewrite.\n";

    #[test]
    fn a_review_patch_shows_its_notes_then_the_aligned_lines() {
        let out = view_patch(REVIEW, &ViewOptions::default());
        assert_eq!(
            out,
            "copyholder review of r.md: ollama m\n1. line 1, source b.md:1. Reason: r\n\n\
             --- a/r.md\n+++ b/r.md\n@@ -1 +1 @@\n\
             -Led the            API rewrite.\n\
             +Led the idempotent API rewrite.\n"
        );
    }

    #[test]
    fn notes_ending_in_a_blank_line_get_just_one() {
        let out = view_patch("copyholder review of r.md: m\n1. line 1, x\n\n--- a/r.md\n+++ b/r.md\n", &ViewOptions::default());
        assert_eq!(out, "copyholder review of r.md: m\n1. line 1, x\n\n--- a/r.md\n+++ b/r.md\n");
    }

    #[test]
    fn two_files_show_the_same_blocks_without_notes() {
        let (_, rest) = notes::split(REVIEW);
        let from_patch = view_patch(rest, &ViewOptions::default());
        let from_files = view_files("Led the API rewrite.\n", "Led the idempotent API rewrite.\n", &ViewOptions::default());
        assert!(from_patch.ends_with(&from_files), "{from_patch}\n{from_files}");
        assert_eq!(plain_files("a\n", "b\n", &ViewOptions::default()), "-a\n+b\n");
    }

    /// Answers in order, recording what it was shown.
    struct Scripted {
        answers: Vec<Answer>,
        shown: Vec<String>,
        terminal: bool,
    }

    impl Prompt for Scripted {
        fn is_terminal(&self) -> bool {
            self.terminal
        }
        fn ask(&mut self, shown: &str) -> Answer {
            self.shown.push(shown.to_string());
            if self.answers.is_empty() { Answer::No } else { self.answers.remove(0) }
        }
    }

    const THREE: &str = "copyholder review of f.md: m\n1. line 1, source b.md:1. Reason: r\n\
        --- a/f.md\n+++ b/f.md\n@@ -1,5 +1,5 @@\n-one\n+ONE\n two\n-three\n+THREE\n four\n-five\n+FIVE\n";

    fn interactive(answers: Vec<Answer>, check: bool) -> (Result<Option<Vec<apply::Step>>, Error>, String, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f.md"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
        let options = apply::ApplyOptions { directory: Some(dir.path().into()), check, ..apply::ApplyOptions::default() };
        let mut prompt = Scripted { answers, shown: vec![], terminal: true };
        let result = apply_interactive(THREE, "p", &options, &ViewOptions::default(), &mut prompt);
        (result, std::fs::read_to_string(dir.path().join("f.md")).unwrap(), prompt.shown)
    }

    #[test]
    fn interactive_applies_only_the_accepted_blocks() {
        let (result, text, shown) = interactive(vec![Answer::Yes, Answer::No, Answer::Yes], false);
        assert_eq!(result.unwrap().unwrap(), [apply::Step::Patched("f.md".into())]);
        assert_eq!(text, "ONE\ntwo\nthree\nfour\nFIVE\n");
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[1], "change 2 of 3 in f.md\n1. line 1, source b.md:1. Reason: r\n\n@@ -3,1 +3,1 @@\n-three\n+THREE\n");
    }

    #[test]
    fn quitting_declines_the_rest_and_declining_all_writes_nothing() {
        let (result, text, shown) = interactive(vec![Answer::Quit], false);
        assert_eq!(result.unwrap(), None);
        assert_eq!(text, "one\ntwo\nthree\nfour\nfive\n");
        assert_eq!(shown.len(), 1);
    }

    #[test]
    fn interactive_check_reports_without_writing() {
        let (result, text, _) = interactive(vec![Answer::Yes], true);
        assert_eq!(result.unwrap().unwrap().len(), 1);
        assert_eq!(text, "one\ntwo\nthree\nfour\nfive\n");
    }

    #[test]
    fn interactive_needs_a_terminal() {
        let mut prompt = Scripted { answers: vec![], shown: vec![], terminal: false };
        let e = apply_interactive(THREE, "p", &apply::ApplyOptions::default(), &ViewOptions::default(), &mut prompt).unwrap_err();
        assert!(matches!(e, Error::NeedsTerminal));
        assert!(prompt.shown.is_empty());
    }

    #[test]
    fn reading_a_missing_file_says_which() {
        let e = read_input("no/such/file.patch").unwrap_err();
        assert!(e.to_string().starts_with("can't read no/such/file.patch: "), "{e}");
    }

    #[test]
    fn the_plain_form_has_no_color_codes() {
        let colored = ViewOptions { color: true, ..ViewOptions::default() };
        assert!(!plain_patch(REVIEW, &colored).contains('\u{1b}'));
    }

    #[test]
    fn copying_reports_whether_it_worked_and_skips_empty_output() {
        let works = FakeClipboard { copied: RefCell::new(vec![]), works: true };
        assert_eq!(copy_output("x", &works), Some("(copied to clipboard)"));
        assert_eq!(works.copied.borrow().as_slice(), ["x"]);
        assert_eq!(copy_output("", &works), None);
        let broken = FakeClipboard { copied: RefCell::new(vec![]), works: false };
        assert_eq!(copy_output("x", &broken), Some("(pbcopy unavailable; not copied)"));
    }
}
