//! Candidates: the document's lines whose words no bank line has (specs/005-bank-backport
//! research R2).

use std::collections::HashSet;

use crate::review::checks::strip_markup;

/// A document line the bank lacks (data-model.md `Candidate`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// 1-based line in the document.
    pub line: usize,
    /// The line as written.
    pub text: String,
}

/// The lowercase words of a line, without markup, list markers or punctuation.
#[must_use]
pub fn words(line: &str) -> Vec<String> {
    strip_markup(line).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// `words` joined, with a space at each end, so a contiguous run matches as a substring.
fn joined(words: &[String]) -> String {
    format!(" {} ", words.join(" "))
}

/// The document's body lines: front matter (between `+++` or `---` lines), blank lines and
/// headings are skipped.
fn body(document: &str) -> impl Iterator<Item = (usize, &str)> {
    let lines: Vec<&str> = document.lines().collect();
    let start = match lines.first().map(|l| l.trim_end()) {
        Some(fence @ ("+++" | "---")) => lines.iter().skip(1).position(|l| l.trim_end() == fence).map_or(0, |end| end + 2),
        _ => 0,
    };
    document.lines().enumerate().skip(start).filter(|(_, l)| !l.trim_start().starts_with('#')).map(|(i, l)| (i + 1, l))
}

/// Every body line of `document` whose words are a contiguous run in no line of any of
/// `bank_texts`. The same words twice give one candidate, at the first line.
#[must_use]
pub fn find<'a>(document: &str, bank_texts: impl IntoIterator<Item = &'a str>) -> Vec<Candidate> {
    let bank: Vec<String> = bank_texts.into_iter().flat_map(str::lines).map(|l| joined(&words(l))).collect();
    let mut seen = HashSet::new();
    body(document)
        .filter_map(|(line, text)| {
            let w = words(text);
            if w.is_empty() {
                return None;
            }
            let key = joined(&w);
            let known = bank.iter().any(|b| b.contains(&key));
            (!known && seen.insert(key)).then(|| Candidate { line, text: text.to_string() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANK: &str = "# Bullets\n\n- Designed an idempotent payments API that handled 2,000 requests per second.\n- Mentored four engineers.\n";

    fn lines(doc: &str) -> Vec<usize> {
        find(doc, [BANK]).iter().map(|c| c.line).collect()
    }

    #[test]
    fn words_ignore_case_markup_and_punctuation() {
        assert_eq!(words("- **Designed** an API, at 2,000 rps."), ["designed", "an", "api", "at", "2", "000", "rps"]);
        assert_eq!(words("1. First"), ["first"]);
        assert!(words("---").is_empty());
    }

    #[test]
    fn front_matter_headings_and_blank_lines_are_skipped() {
        let doc = "+++\ntitle = \"Foo Bar\"\nkeywords = [\"Qux\"]\n+++\n# Foo Bar\n\n## Experience\n\nNew line here.\n";
        assert_eq!(lines(doc), [9]);
        assert_eq!(lines("---\nkeywords: Qux\n---\nNew line here.\n"), [4]);
    }

    #[test]
    fn case_spacing_punctuation_and_list_markers_are_ignored() {
        let doc = "* designed AN idempotent   payments API that handled 2,000 requests per second\nMentored four engineers!\n";
        assert!(lines(doc).is_empty());
    }

    #[test]
    fn a_shortened_bank_bullet_is_not_new_but_a_reworded_one_is() {
        assert!(lines("- Designed an idempotent payments API.\n").is_empty());
        assert_eq!(lines("- Designed a payments API.\n"), [1]);
    }

    #[test]
    fn repeated_text_is_one_candidate_and_its_text_is_kept() {
        let c = find("- Led the Qux team.\n\n- led the qux team\n", [BANK]);
        assert_eq!(c, [Candidate { line: 1, text: "- Led the Qux team.".into() }]);
    }

    #[test]
    fn every_bank_text_counts() {
        let resume = "Foo Bar\nfirst.last@example.com\n";
        assert!(find("Foo Bar\n", [BANK, resume]).is_empty());
    }

    #[test]
    fn a_document_without_closing_front_matter_is_all_body() {
        assert_eq!(lines("---\nNew line here.\n"), [2]);
    }
}
