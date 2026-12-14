//! The notes `review` and `bank` write before their diffs (specs/004-view-apply research R3,
//! specs/005-bank-backport research R7).

/// The first line of every review patch.
pub const HEADER_PREFIX: &str = "copyholder review of ";
/// The first line of every bank patch.
pub const BANK_HEADER_PREFIX: &str = "copyholder bank of ";

/// A review patch's notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notes {
    /// Every line before the first `--- `, as written.
    pub text: String,
    /// Each numbered note: the file it names, if any, the line it starts at, and the note line.
    pub items: Vec<(Option<String>, usize, String)>,
}

/// Splits a patch into its notes, if it is a review patch, and the rest.
#[must_use]
pub fn split(patch: &str) -> (Option<Notes>, &str) {
    if !patch.starts_with(HEADER_PREFIX) && !patch.starts_with(BANK_HEADER_PREFIX) {
        return (None, patch);
    }
    let mut end = patch.len();
    let mut offset = 0;
    for line in patch.split_inclusive('\n') {
        if line.starts_with("--- ") {
            end = offset;
            break;
        }
        offset += line.len();
    }
    let text = &patch[..end];
    let items = text.lines().skip(1).filter_map(|l| item_line(l).map(|(f, n)| (f, n, l.to_string()))).collect();
    (Some(Notes { text: text.to_string(), items }), &patch[end..])
}

/// The file and line of a note such as `2. line 14, source …` or
/// `1. bank/bullets.markdown line 3: …`.
fn item_line(line: &str) -> Option<(Option<String>, usize)> {
    let (number, rest) = line.split_once(". ")?;
    number.parse::<usize>().ok()?;
    let (file, rest) = if let Some(rest) = rest.strip_prefix("line ") {
        (None, rest)
    } else {
        let (file, rest) = rest.split_once(" line ")?;
        (Some(file.to_string()), rest)
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some((file, digits.parse().ok()?))
}

impl Notes {
    /// The note for a change block in `file` whose first old line is `line`: the one with the
    /// largest line at or before it, among the notes for that file (or naming no file).
    #[must_use]
    pub fn for_line(&self, file: &str, line: usize) -> Option<&str> {
        self.items
            .iter()
            .filter(|(f, l, _)| *l <= line && f.as_deref().is_none_or(|f| f == file))
            .max_by_key(|(_, l, _)| *l)
            .map(|(_, _, t)| t.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REVIEW: &str = "copyholder review of resume.markdown: ollama qwen\n\
        1. line 3, source bullets.markdown:2. Reason: bank wording\n\
        2. line 9, source work-history.markdown:4  [reworded bank item]. Reason: r\n\
        --- a/resume.markdown\n+++ b/resume.markdown\n@@ -3 +3 @@\n-a\n+b\n";

    #[test]
    fn a_review_patch_has_notes_before_the_diff() {
        let (notes, rest) = split(REVIEW);
        let notes = notes.unwrap();
        assert!(notes.text.starts_with(HEADER_PREFIX));
        assert!(notes.text.ends_with("Reason: r\n"));
        assert!(rest.starts_with("--- a/resume.markdown\n"));
        assert_eq!(notes.items.iter().map(|(_, l, _)| *l).collect::<Vec<_>>(), [3, 9]);
    }

    #[test]
    fn a_git_diff_has_no_notes() {
        let diff = "diff --git a/x b/x\n--- a/x\n+++ b/x\n";
        assert_eq!(split(diff), (None, diff));
    }

    #[test]
    fn a_note_line_without_a_line_number_is_kept_as_text_only() {
        let (notes, _) = split("copyholder review of r.md: m\nsomething else\n1. line x\n--- a/r.md\n");
        let notes = notes.unwrap();
        assert!(notes.items.is_empty());
        assert!(notes.text.contains("something else"));
    }

    #[test]
    fn notes_without_a_diff_are_all_notes() {
        let (notes, rest) = split("copyholder review of r.md: m\n");
        assert_eq!(notes.unwrap().text, "copyholder review of r.md: m\n");
        assert_eq!(rest, "");
    }

    #[test]
    fn a_block_gets_the_last_note_at_or_before_it() {
        let (notes, _) = split(REVIEW);
        let notes = notes.unwrap();
        assert_eq!(notes.for_line("resume.markdown", 2), None);
        assert!(notes.for_line("resume.markdown", 3).unwrap().starts_with("1."));
        assert!(notes.for_line("resume.markdown", 8).unwrap().starts_with("1."));
        assert!(notes.for_line("resume.markdown", 12).unwrap().starts_with("2."));
    }

    #[test]
    fn bank_notes_name_their_file() {
        let patch = "copyholder bank of a/r.md: m\n\
            1. bank/bullets.markdown line 3: new under \"Qux\", from document line 9. Reason: r\n\
            2. bank/profiles.markdown line 4: rewrite, from document line 2. Reason: r\n\n--- a/bank/bullets.markdown\n";
        let (notes, rest) = split(patch);
        let notes = notes.unwrap();
        assert!(rest.starts_with("--- a/bank/bullets.markdown"));
        assert_eq!(notes.items[0].0.as_deref(), Some("bank/bullets.markdown"));
        assert!(notes.for_line("bank/bullets.markdown", 5).unwrap().starts_with("1."));
        assert!(notes.for_line("bank/profiles.markdown", 5).unwrap().starts_with("2."));
        assert_eq!(notes.for_line("bank/profiles.markdown", 3), None);
    }
}
