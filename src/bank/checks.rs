//! What copyholder does with each suggested bank change (specs/005-bank-backport research R5).
//! The first failing rule decides; only code decides, whatever the model was told.

use std::collections::HashSet;

use super::answer::{BankChange, Kind};
use super::candidates::{Candidate, words};
use super::edit::{Texts, count_item, has_heading, items};
use crate::patch::diff::ratio;
use crate::review::checks::{contains_word, fact_words, strip_markup, token_set};
use crate::review::sources::NeverUse;

/// A new line this similar to an existing item is a near-duplicate (research R5 rule 4).
pub const NEAR_DUPLICATE: f64 = 0.75;

/// data-model.md `Checked.verdict`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// `new_heading`: the change adds a heading the file didn't have.
    Kept { new_heading: bool },
    Dropped { reason: String },
}

/// A change with its verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub change: BankChange,
    pub verdict: Verdict,
}

impl Checked {
    #[must_use]
    pub fn is_kept(&self) -> bool {
        matches!(self.verdict, Verdict::Kept { .. })
    }
}

/// What the checks compare against.
pub struct Rules<'a> {
    pub candidates: &'a [Candidate],
    /// The current text of each target file.
    pub texts: &'a Texts,
    /// Every bank file's text, targets or not.
    pub bank: Vec<&'a str>,
    pub job: &'a str,
    pub never_use: &'a [NeverUse],
    pub folder: HashSet<&'a str>,
}

fn drop(reason: impl Into<String>) -> Verdict {
    Verdict::Dropped { reason: reason.into() }
}

impl Rules<'_> {
    fn verdict(&self, change: &BankChange, used: &[(usize, usize)], bank_facts: &HashSet<String>, job_facts: &HashSet<String>) -> Verdict {
        let Some(candidate) = self.candidates.iter().find(|c| c.line == change.candidate) else { return drop("unsourced") };
        if words(&change.quote) != words(&candidate.text) {
            return drop("unsourced");
        }
        if let Some((_, n)) = used.iter().find(|(line, _)| *line == change.candidate) {
            return drop(format!("same candidate as change {n}"));
        }
        if change.line.contains('\n') {
            return drop("more than one line");
        }
        if change.line.trim().is_empty() {
            return drop("adds an empty line");
        }
        let text = self.texts.get(&change.file).and_then(Option::as_deref);
        match change.kind {
            Kind::Rewrite => {
                if text.map_or(0, |t| count_item(t, &change.replaces)) != 1 {
                    return drop("doesn't match the bank");
                }
            }
            Kind::New => {
                let new = strip_markup(&change.line).to_lowercase();
                if let Some(item) = text.map(items).unwrap_or_default().into_iter().find(|i| ratio(&new, &strip_markup(i).to_lowercase()) >= NEAR_DUPLICATE) {
                    return drop(format!("near-duplicate of \"{item}\"; mark it a rewrite"));
                }
            }
        }
        if let Some(n) = self.never_use.iter().find(|n| contains_word(&change.line, &n.item)) {
            return drop(format!("contains NEVER USE item \"{}\" ({})", n.item, n.file.display()));
        }
        let quoted = token_set([candidate.text.as_str()]);
        for t in fact_words(&[change.line.as_str()], &self.folder) {
            let low = t.to_lowercase();
            if bank_facts.contains(&low) {
                continue;
            }
            if job_facts.contains(&low) {
                return drop(format!("\"{t}\" is only in the job description"));
            }
            if !quoted.contains(&low) {
                return drop(format!("\"{t}\" is in neither the bank nor the document"));
            }
        }
        Verdict::Kept { new_heading: change.kind == Kind::New && !has_heading(text, &change.heading) }
    }
}

/// Checks every change in order, returning a verdict for each.
#[must_use]
pub fn check(changes: &[BankChange], rules: &Rules<'_>) -> Vec<Checked> {
    let bank_facts = token_set(rules.bank.iter().copied());
    let job_facts = token_set([rules.job]);
    let mut used: Vec<(usize, usize)> = Vec::new();
    let mut headings: HashSet<(super::answer::BankFile, String)> = HashSet::new();
    changes
        .iter()
        .enumerate()
        .map(|(i, change)| {
            let mut verdict = rules.verdict(change, &used, &bank_facts, &job_facts);
            if let Verdict::Kept { new_heading } = &mut verdict {
                used.push((change.candidate, i + 1));
                // Only the first change under a new heading adds it.
                *new_heading = *new_heading && headings.insert((change.file, change.heading.trim().to_lowercase()));
            }
            Checked { change: change.clone(), verdict }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use super::*;
    use crate::bank::answer::BankFile;
    use crate::bank::edit::tests::change;

    const BULLETS: &str = "# Bullets\n\n## Qux Corp\n\n- Built the payments ledger.\n- Mentored four engineers through their first on-call rotations.\n\n## NEVER USE\n\n- rockstar\n";
    const HISTORY: &str = "# Work History\n\n## Qux Corp, 1975--1980\n\n- Ledger: cut p99 latency 38%.\n";
    const JOB: &str = "Wanted: Kafka, Kubernetes, 99.99% uptime.\n";

    fn candidates() -> Vec<Candidate> {
        [
            (3, "- Built the double-entry payments ledger."),
            (4, "- Mentored four engineers through their first on-call rotation."),
            (5, "- Ran Kafka at Qux Corp."),
            (6, "- Cut p99 latency 38% across 12 services."),
            (7, "- Kept 99.99% uptime."),
            (8, "- Wrote the Kubernetes runbooks."),
        ]
        .into_iter()
        .map(|(line, text)| Candidate { line, text: text.into() })
        .collect()
    }

    fn run(changes: &[BankChange]) -> Vec<Verdict> {
        let texts: Texts = BTreeMap::from([(BankFile::Bullets, Some(BULLETS.to_string())), (BankFile::WorkHistory, Some(HISTORY.to_string()))]);
        let never_use = [NeverUse { item: "Kubernetes".into(), file: PathBuf::from("bank/profiles.markdown") }];
        let c = candidates();
        let rules = Rules { candidates: &c, texts: &texts, bank: vec![BULLETS, HISTORY], job: JOB, never_use: &never_use, folder: HashSet::from(["qux", "corp"]) };
        check(changes, &rules).into_iter().map(|c| c.verdict).collect()
    }

    fn from(line: usize, quote: &str, mut c: BankChange) -> BankChange {
        c.candidate = line;
        c.quote = quote.into();
        c
    }

    fn reason(v: &Verdict) -> &str {
        match v {
            Verdict::Dropped { reason } => reason,
            Verdict::Kept { .. } => "kept",
        }
    }

    #[test]
    fn the_quote_must_be_the_candidate() {
        let c = change(BankFile::Bullets, "Qux Corp", Kind::New, "", "- Wrote docs.");
        assert_eq!(reason(&run(&[from(99, "x", c.clone())])[0]), "unsourced");
        assert_eq!(reason(&run(&[from(3, "Built a ledger", c.clone())])[0]), "unsourced");
        let ok = from(3, "built the DOUBLE-ENTRY payments ledger", change(BankFile::Bullets, "Qux Corp", Kind::Rewrite, "- Built the payments ledger.", "- Built the double-entry payments ledger."));
        assert_eq!(run(&[ok])[0], Verdict::Kept { new_heading: false });
    }

    #[test]
    fn a_rewrite_must_match_one_item_outside_never_use() {
        let r = |replaces: &str| from(3, "Built the double-entry payments ledger.", change(BankFile::Bullets, "", Kind::Rewrite, replaces, "- Built the double-entry payments ledger."));
        assert_eq!(reason(&run(&[r("- Built a ledger.")])[0]), "doesn't match the bank");
        assert_eq!(reason(&run(&[r("- rockstar")])[0]), "doesn't match the bank");
        let missing = from(3, "Built the double-entry payments ledger.", change(BankFile::Profiles, "", Kind::Rewrite, "- x", "- y"));
        assert_eq!(reason(&run(&[missing])[0]), "doesn't match the bank");
    }

    #[test]
    fn a_new_line_close_to_an_item_is_a_near_duplicate() {
        let near = from(4, "Mentored four engineers through their first on-call rotation.", change(BankFile::Bullets, "Qux Corp", Kind::New, "", "- Mentored four engineers through their first on-call rotation."));
        let v = run(&[near]);
        assert!(reason(&v[0]).starts_with("near-duplicate of \"- Mentored four engineers"), "{v:?}");
        assert!(ratio("mentored four engineers", "mentored four engineers through their first on-call rotations.") < NEAR_DUPLICATE);
    }

    #[test]
    fn a_candidate_is_used_once_and_lines_are_single() {
        let a = from(6, "Cut p99 latency 38% across 12 services.", change(BankFile::WorkHistory, "Qux Corp, 1975--1980", Kind::New, "", "- Cut p99 latency 38% across 12 services."));
        let v = run(&[a.clone(), a.clone()]);
        assert_eq!(v[0], Verdict::Kept { new_heading: false });
        assert_eq!(reason(&v[1]), "same candidate as change 1");
        let mut two = a.clone();
        two.line = "- a\n- b".into();
        assert_eq!(reason(&run(&[two])[0]), "more than one line");
        let mut empty = a;
        empty.line = "  ".into();
        assert_eq!(reason(&run(&[empty])[0]), "adds an empty line");
    }

    #[test]
    fn never_use_and_job_only_facts_are_dropped_and_document_facts_kept() {
        let kube = from(8, "Wrote the Kubernetes runbooks.", change(BankFile::Bullets, "Qux Corp", Kind::New, "", "- Wrote the Kubernetes runbooks."));
        assert_eq!(reason(&run(&[kube])[0]), "contains NEVER USE item \"Kubernetes\" (bank/profiles.markdown)");
        let kafka = from(5, "Ran Kafka at Qux Corp.", change(BankFile::Bullets, "Qux Corp", Kind::New, "", "- Ran Kafka at Qux Corp."));
        assert_eq!(reason(&run(&[kafka])[0]), "\"Kafka\" is only in the job description");
        let uptime = from(7, "Kept 99.99% uptime.", change(BankFile::Bullets, "Qux Corp", Kind::New, "", "- Kept 99.99% uptime."));
        assert_eq!(reason(&run(&[uptime])[0]), "\"99.99%\" is only in the job description");
        let invented = from(6, "Cut p99 latency 38% across 12 services.", change(BankFile::WorkHistory, "", Kind::New, "", "- Sped up settlements by 45%."));
        assert_eq!(reason(&run(&[invented])[0]), "\"45%\" is in neither the bank nor the document");
        let doc_only = from(6, "Cut p99 latency 38% across 12 services.", change(BankFile::WorkHistory, "", Kind::New, "", "- Cut p99 latency 38% across 12 services."));
        assert_eq!(run(&[doc_only])[0], Verdict::Kept { new_heading: false }, "12 is only in the document: kept (clarification 1)");
        let trimmed = from(3, "Built the double-entry payments ledger.", change(BankFile::WorkHistory, "", Kind::Rewrite, "- Ledger: cut p99 latency 38%.", "- Built the double-entry payments ledger."));
        assert_eq!(run(&[trimmed])[0], Verdict::Kept { new_heading: false }, "a rewrite may drop 38% (clarification 3)");
    }

    #[test]
    fn only_the_first_change_under_a_new_heading_adds_it() {
        let a = from(6, "Cut p99 latency 38% across 12 services.", change(BankFile::Bullets, "Corge Systems", Kind::New, "", "- Cut p99 latency 38% across 12 services."));
        let b = from(3, "Built the double-entry payments ledger.", change(BankFile::Bullets, "corge systems ", Kind::New, "", "- Owned double-entry bookkeeping end to end."));
        assert_eq!(run(&[a, b]), [Verdict::Kept { new_heading: true }, Verdict::Kept { new_heading: false }]);
    }
}
