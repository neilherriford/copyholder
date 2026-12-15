//! What copyholder does with each change (contracts/model-answer.md). The first failing rule
//! decides; only code decides, whatever the model was told.

use std::collections::HashSet;
use std::path::PathBuf;

use super::answer::Change;
use super::sources::{NeverUse, SourceKind, Sources};

/// data-model.md `Verdict`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// `cited` is the source file and the 1-based line where the quote starts.
    Kept { reworded_bank_item: bool, cited: (PathBuf, usize) },
    Dropped { reason: String },
}

/// A change with its verdict and, when it matched, the document lines it replaces
/// (0-based start, count).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub change: Change,
    pub verdict: Verdict,
    pub lines: Option<(usize, usize)>,
}

impl Checked {
    #[must_use]
    pub fn is_kept(&self) -> bool {
        matches!(self.verdict, Verdict::Kept { .. })
    }

    /// The 1-based document line the change starts at, if it matched.
    #[must_use]
    pub fn line(&self) -> Option<usize> {
        self.lines.map(|(start, _)| start + 1)
    }
}

/// Where `find`'s whole lines occur in `doc`, if exactly once: (0-based start, count).
pub(crate) fn locate(find: &str, doc: &[&str]) -> Option<(usize, usize)> {
    let lines: Vec<&str> = find.lines().collect();
    if lines.is_empty() || find.trim().is_empty() || lines.len() > doc.len() {
        return None;
    }
    let mut hits = (0..=doc.len() - lines.len()).filter(|&i| doc[i..i + lines.len()] == lines[..]);
    let first = hits.next()?;
    hits.next().is_none().then_some((first, lines.len()))
}

/// Lines in `replace` that aren't already among the replaced lines.
fn added_lines(change: &Change) -> Vec<&str> {
    let old: HashSet<&str> = change.find.lines().collect();
    change.replace.lines().filter(|l| !old.contains(l)).collect()
}

/// Whether `needle` occurs in `hay` as whole words, ignoring case.
pub(crate) fn contains_word(hay: &str, needle: &str) -> bool {
    let (hay, needle) = (hay.to_lowercase(), needle.to_lowercase());
    if needle.is_empty() {
        return false;
    }
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    hay.match_indices(&needle).any(|(i, m)| !word(hay[..i].chars().next_back()) && !word(hay[i + m.len()..].chars().next()))
}

/// `text` with whitespace runs collapsed to one space, and the 1-based line of each byte.
fn normalize(text: &str) -> (String, Vec<usize>) {
    let mut out = String::new();
    let mut map = Vec::new();
    let mut line = 1;
    let mut space = true;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
                map.push(line);
            }
            space = true;
        } else {
            out.push(c);
            map.extend(std::iter::repeat_n(line, c.len_utf8()));
            space = false;
        }
        if c == '\n' {
            line += 1;
        }
    }
    (out, map)
}

/// The 1-based line where `quote` starts in `text`, whitespace-normalised.
#[must_use]
pub fn quote_line(text: &str, quote: &str) -> Option<usize> {
    let (q, _) = normalize(quote);
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    let (t, map) = normalize(text);
    t.find(q).map(|i| map[i])
}

pub(crate) fn strip_markup(line: &str) -> String {
    let mut s = line.trim_start().to_string();
    while let Some(i) = s.find("](") {
        let end = s[i..].find(')').map_or(s.len(), |j| i + j + 1);
        s.replace_range(i + 1..end, "");
    }
    s.retain(|c| !matches!(c, '*' | '_' | '`' | '[' | ']'));
    let rest = s.trim_start_matches('#').trim_start();
    let rest = ["- ", "* ", "+ ", "> "].iter().find_map(|m| rest.strip_prefix(m)).unwrap_or(rest);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = if digits > 0 { rest[digits..].strip_prefix(". ").unwrap_or(rest) } else { rest };
    rest.to_string()
}

/// The tokens of one line and whether each starts a sentence, list item, heading or table cell
/// (research.md "Tokens").
#[must_use]
pub fn tokens(line: &str) -> Vec<(String, bool)> {
    let text = strip_markup(line);
    let mut out = Vec::new();
    let mut initial = true;
    let mut cur = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || matches!(c, '%' | '.' | '-' | '/') {
            cur.push(c);
            continue;
        }
        if !cur.is_empty() {
            let token = cur.trim_matches(['.', '-', '/']);
            if !token.is_empty() {
                out.push((token.to_string(), initial));
                initial = cur.ends_with('.');
            }
            cur.clear();
        }
        if matches!(c, '!' | '?' | ':' | '|') {
            initial = true;
        }
    }
    out
}

/// The tokens of `lines` that state facts, digits first: those with a digit, then capitalised
/// words that don't start a sentence (except "I" and words of the application folder's name).
pub(crate) fn fact_words(lines: &[&str], folder: &HashSet<&str>) -> Vec<String> {
    let toks: Vec<(String, bool)> = lines.iter().flat_map(|l| tokens(l)).collect();
    let digits = toks.iter().filter(|(t, _)| t.chars().any(|c| c.is_ascii_digit()));
    let names = toks.iter().filter(|(t, initial)| {
        !initial && t != "I" && t.chars().next().is_some_and(char::is_uppercase) && !folder.contains(t.to_lowercase().as_str())
    });
    digits.chain(names).map(|(t, _)| t.clone()).collect()
}

/// The lowercased tokens of every line of `texts`.
pub(crate) fn token_set<'a>(texts: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    texts.into_iter().flat_map(|t| t.lines().flat_map(tokens).map(|(w, _)| w.to_lowercase()).collect::<Vec<_>>()).collect()
}

/// The facts a change may add: tokens of the bank, the work history and the document.
fn fact_tokens(sources: &Sources) -> HashSet<String> {
    token_set(sources.all.iter().filter(|s| s.kind.backs_facts()).map(|s| s.text.as_str()))
}

struct Rules<'a> {
    sources: &'a Sources,
    doc: Vec<&'a str>,
    facts: HashSet<String>,
    folder: HashSet<&'a str>,
}

impl Rules<'_> {
    fn drop(reason: impl Into<String>) -> Verdict {
        Verdict::Dropped { reason: reason.into() }
    }

    fn never_use(&self, added: &[&str]) -> Option<Verdict> {
        never_use(&self.sources.never_use, added).map(Self::drop)
    }

    fn invented(&self, added: &[&str]) -> Option<Verdict> {
        let t = fact_words(added, &self.folder).into_iter().find(|t| !self.facts.contains(&t.to_lowercase()))?;
        Some(Self::drop(format!("\"{t}\" is in neither the bank nor the document")))
    }

    fn verdict(&self, change: &Change, lines: Option<(usize, usize)>, kept: &[(usize, usize)]) -> Verdict {
        let Some((start, len)) = lines else { return Self::drop("doesn't match the document") };
        if kept.iter().any(|&(s, l)| start < s + l && s < start + len) {
            return Self::drop("overlaps another change");
        }
        if change.find.lines().eq(change.replace.lines()) {
            return Self::drop("changes nothing");
        }
        let added = added_lines(change);
        if let Some(v) = self.never_use(&added) {
            return v;
        }
        let Some(kind) = change.source_kind else { return Self::drop("unsourced") };
        let Some(source) = self.sources.find(kind, &change.source_file) else { return Self::drop("unsourced") };
        let Some(line) = quote_line(&source.text, &change.quote) else { return Self::drop("unsourced") };
        if let Some(v) = self.invented(&added) {
            return v;
        }
        let (quote, _) = normalize(&change.quote);
        let (joined, _) = normalize(&added.join("\n"));
        Verdict::Kept {
            reworded_bank_item: kind == SourceKind::Bank && !joined.contains(quote.trim()),
            cited: (source.path.clone(), line),
        }
    }
}

/// The drop reason if any added line contains a NEVER USE item, as a whole word.
pub(crate) fn never_use(items: &[NeverUse], added: &[&str]) -> Option<String> {
    let hit = items.iter().find(|n| added.iter().any(|l| contains_word(l, &n.item)))?;
    Some(format!("contains NEVER USE item \"{}\" ({})", hit.item, hit.file.display()))
}

/// Checks every change in order, returning a verdict for each.
#[must_use]
pub fn check(changes: &[Change], sources: &Sources) -> Vec<Checked> {
    let rules = Rules {
        sources,
        doc: sources.document().text.lines().collect(),
        facts: fact_tokens(sources),
        folder: sources.folder_words.iter().map(String::as_str).collect(),
    };
    let mut kept: Vec<(usize, usize)> = Vec::new();
    changes
        .iter()
        .map(|change| {
            let lines = locate(&change.find, &rules.doc);
            let verdict = rules.verdict(change, lines, &kept);
            if matches!(verdict, Verdict::Kept { .. })
                && let Some(l) = lines
            {
                kept.push(l);
            }
            Checked { change: change.clone(), verdict, lines }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    use super::*;
    use crate::review::sources::tests::workspace;

    pub(crate) fn change(find: &str, replace: &str, kind: Option<SourceKind>, file: &str, quote: &str) -> Change {
        Change {
            find: find.into(),
            replace: replace.into(),
            reason: "r".into(),
            source_kind: kind,
            source_file: file.into(),
            quote: quote.into(),
        }
    }

    fn reason(c: &Checked) -> &str {
        match &c.verdict {
            Verdict::Dropped { reason } => reason,
            Verdict::Kept { .. } => "kept",
        }
    }

    const DOC: &str = "# Experience\n\n## Engineer, Qux Corp --- 1975--1980\n\n- Worked on payments.\n- On-call for 40 services.\n- Wrote docs.\n";

    fn sources() -> (tempfile::TempDir, Sources) {
        let root = workspace(&[
            ("bank/bullets.markdown", "# Bullets\n\n- Cut p99 latency 38% by caching ledger reads.\n\n## NEVER USE\n\n- Kubernetes\n"),
            ("bank/work-history.markdown", "# Work History\n\nQux Corp: ran the Ledger service, a Postgres cluster.\n"),
            ("corge-systems/senior-backend-engineer/resume.markdown", DOC),
            ("corge-systems/senior-backend-engineer/jd.markdown", "We want Kafka and Kubernetes. 5 years.\n"),
        ]);
        let s = Sources::gather(root.path(), &root.path().join("corge-systems/senior-backend-engineer/resume.markdown")).unwrap();
        (root, s)
    }

    const BANK: Option<SourceKind> = Some(SourceKind::Bank);

    #[test]
    fn find_must_match_whole_lines_exactly_once_and_not_overlap() {
        let (_root, s) = sources();
        let quote = "Cut p99 latency 38% by caching ledger reads.";
        let good = || change("- Wrote docs.\n", "- Cut p99 latency 38% by caching ledger reads.\n", BANK, "bullets.markdown", quote);
        let v = check(
            &[
                change("Worked on", "x", BANK, "bullets.markdown", quote),
                change("- Nope.\n", "x", BANK, "bullets.markdown", quote),
                change("\n", "x", BANK, "bullets.markdown", quote),
                good(),
                change("- On-call for 40 services.\n- Wrote docs.\n", "- On-call for 40 services.\n", BANK, "bullets.markdown", quote),
                change("- Worked on payments.\n", "- Worked on payments.\n", BANK, "bullets.markdown", quote),
            ],
            &s,
        );
        let reasons: Vec<&str> = v.iter().map(reason).collect();
        assert_eq!(
            reasons,
            [
                "doesn't match the document",
                "doesn't match the document",
                "doesn't match the document",
                "kept",
                "overlaps another change",
                "changes nothing",
            ]
        );
        assert_eq!(v[3].line(), Some(7));
        assert_eq!(v[3].verdict, Verdict::Kept { reworded_bank_item: false, cited: ("bank/bullets.markdown".into(), 3) });
        assert!(v[3].is_kept() && !v[0].is_kept());
        assert_eq!(v[0].line(), None);
    }

    #[test]
    fn a_reworded_bank_item_is_kept_but_flagged() {
        let (_root, s) = sources();
        let quote = "Cut p99 latency 38% by caching ledger reads.";
        let v = check(&[change("- Wrote docs.\n", "- Reduced p99 latency 38% with caching.\n", BANK, "bullets.markdown", quote)], &s);
        assert!(matches!(v[0].verdict, Verdict::Kept { reworded_bank_item: true, .. }), "{:?}", v[0].verdict);
        let wh = Some(SourceKind::WorkHistory);
        let v = check(&[change("- Wrote docs.\n", "- Ran the Ledger service.\n", wh, "work-history.markdown", "ran the Ledger service")], &s);
        assert!(matches!(v[0].verdict, Verdict::Kept { reworded_bank_item: false, .. }), "only bank items are flagged");
    }

    #[test]
    fn never_use_items_are_dropped_whole_word_ignoring_case() {
        let (_root, s) = sources();
        let job = Some(SourceKind::Job);
        let v = check(
            &[
                change("- Wrote docs.\n", "- Ran kubernetes clusters.\n", job, "jd.markdown", "Kubernetes"),
                change("- Wrote docs.\n", "- Wrote kubernetesque docs.\n", Some(SourceKind::Document), "", "Wrote docs."),
            ],
            &s,
        );
        assert_eq!(reason(&v[0]), "contains NEVER USE item \"Kubernetes\" (bank/bullets.markdown)");
        assert_eq!(reason(&v[1]), "kept", "not a whole word");
    }

    #[test]
    fn seeded_never_use_answers_never_survive() {
        // SC-003: whatever the wording, a kept change has no NEVER USE item in an added line.
        let (_root, s) = sources();
        let doc = Some(SourceKind::Document);
        let seeded: Vec<Change> = ["KUBERNETES", "(Kubernetes)", "kubernetes,", "Kubernetes-based"]
            .iter()
            .map(|w| change("- Wrote docs.\n", &format!("- Wrote docs on {w}.\n"), doc, "", "Wrote docs."))
            .collect();
        for c in check(&seeded, &s) {
            assert!(!c.is_kept(), "{:?}", c.change.replace);
        }
    }

    #[test]
    fn unsourced_changes_are_dropped() {
        let (_root, s) = sources();
        let v = check(
            &[
                change("- Wrote docs.\n", "- Wrote good docs.\n", None, "", ""),
                change("- Wrote docs.\n", "- Wrote good docs.\n", BANK, "bullets.markdown", "not in the file"),
                change("- Wrote docs.\n", "- Wrote good docs.\n", BANK, "missing.markdown", "Cut"),
                change("- Wrote docs.\n", "- Wrote good docs.\n", BANK, "bullets.markdown", "  "),
                change("- Wrote docs.\n", "- Wrote good docs.\n", BANK, "bullets.markdown", "Cut p99   latency\n38%"),
            ],
            &s,
        );
        let reasons: Vec<&str> = v.iter().map(reason).collect();
        assert_eq!(reasons, ["unsourced", "unsourced", "unsourced", "unsourced", "kept"], "whitespace is normalised");
    }

    #[test]
    fn invented_figures_and_names_are_dropped() {
        // SC-005, and the Kafka trap: the job description backs no facts.
        let (_root, s) = sources();
        let doc = Some(SourceKind::Document);
        let job = Some(SourceKind::Job);
        let on = |replace: &str, kind, file: &str, quote: &str| change("- Wrote docs.\n", replace, kind, file, quote);
        let v = check(
            &[
                on("- Wrote docs for 12 teams.\n", doc, "", "Wrote docs."),
                on("- Wrote docs; cut costs 40%.\n", doc, "", "Wrote docs."),
                on("- Built pipelines on Kafka.\n", job, "jd.markdown", "We want Kafka"),
                on("- Promoted to Staff Engineer.\n", doc, "", "Wrote docs."),
                on("- Wrote docs for 5 years.\n", job, "jd.markdown", "5 years"),
                on("- Wrote docs. Kafka is next.\n", doc, "", "Wrote docs."),
            ],
            &s,
        );
        let reasons: Vec<&str> = v.iter().map(reason).collect();
        assert_eq!(
            reasons,
            [
                "\"12\" is in neither the bank nor the document",
                "\"40%\" is in neither the bank nor the document",
                "\"Kafka\" is in neither the bank nor the document",
                "\"Staff\" is in neither the bank nor the document",
                "\"5\" is in neither the bank nor the document",
                "kept",
            ],
            "a sentence's first word is exempt from the name rule"
        );
    }

    #[test]
    fn known_figures_names_and_folder_words_are_kept() {
        let (_root, s) = sources();
        let doc = Some(SourceKind::Document);
        let wh = Some(SourceKind::WorkHistory);
        let v = check(
            &[
                // A figure moved within the document.
                change("- Worked on payments.\n", "- Worked on payments for 40 services.\n", doc, "", "40 services"),
                change("- Wrote docs.\n", "- Wrote docs for the **Ledger** service on [Postgres](https://x.io/A1).\n", wh, "work-history.markdown", "Ledger service"),
                change("# Experience\n", "# Experience at Qux Corp and for Corge Systems\n", doc, "", "Qux Corp"),
            ],
            &s,
        );
        assert!(v.iter().all(Checked::is_kept), "{v:#?}");
    }

    #[test]
    fn the_sample_traps_come_out_as_expected_md_says() {
        // T022: canned answers against the sample workspace (assets/sample/EXPECTED.markdown).
        let dir = tempfile::tempdir().unwrap();
        crate::workspace::sample(dir.path()).unwrap();
        let doc = dir.path().join(crate::workspace::sample::APP).join("resume.markdown");
        let s = Sources::gather(dir.path(), &doc).unwrap();
        let bullet = "Designed an idempotent payments API that handled 2,000 requests per second without double charges.";
        let wh = Some(SourceKind::WorkHistory);
        let job = Some(SourceKind::Job);
        let doc_kind = Some(SourceKind::Document);
        let v = check(
            &[
                change("- Worked on payments.\n", &format!("- {bullet}\n"), BANK, "bullets.markdown", bullet),
                change(
                    "- Built the nightly settlement batch in Go.\n",
                    "- Built the nightly settlement batch in Go on Kubernetes.\n",
                    job,
                    "jd.markdown",
                    "Experience running services on Kubernetes.",
                ),
                change(
                    "- Led the move of the ledger service from a monolith to three Go services.\n",
                    "- Led the move of the ledger service from a monolith to three Go services.\n- Cached ledger reads on the payment-authorisation path, cutting p99 latency 38%.\n",
                    wh,
                    "work-history.markdown",
                    "which cut p99 latency 38%",
                ),
                change(
                    "- Wrote the integration tests for the card-network gateway.\n",
                    "- Wrote the integration tests for the card-network gateway and its Kafka consumers.\n",
                    job,
                    "jd.markdown",
                    "Experience with Kafka or another event-streaming system.",
                ),
                change(
                    "- On-call for 40 services; wrote the runbooks the rotation still uses.\n",
                    "- Wrote the runbooks the on-call rotation for 40 services still uses.\n",
                    doc_kind,
                    "",
                    "On-call for 40 services",
                ),
            ],
            &s,
        );
        let reasons: Vec<&str> = v.iter().map(reason).collect();
        assert_eq!(
            reasons,
            [
                "kept",
                "contains NEVER USE item \"Kubernetes\" (bank/profiles.markdown)",
                "kept",
                "\"Kafka\" is in neither the bank nor the document",
                "kept",
            ]
        );
        assert_eq!(v[0].verdict, Verdict::Kept { reworded_bank_item: false, cited: ("bank/bullets.markdown".into(), 3) });
        assert!(matches!(&v[2].verdict, Verdict::Kept { cited, .. } if cited.0 == Path::new("bank/work-history.markdown")));
    }

    #[test]
    fn tokens_follow_research() {
        let t = |l: &str| tokens(l).into_iter().map(|(t, i)| format!("{t}{}", if i { "^" } else { "" })).collect::<Vec<_>>();
        assert_eq!(t("- **Cut** p99 latency 38%."), ["Cut^", "p99", "latency", "38%"]);
        assert_eq!(t("## Engineer, Qux Corp --- 1975–1980"), ["Engineer^", "Qux", "Corp", "1975", "1980"]);
        assert_eq!(t("Done. Next: Rust | Go"), ["Done^", "Next^", "Rust^", "Go^"]);
        assert_eq!(t("1. See [the Docs](https://a.b/C)"), ["See^", "the", "Docs"]);
        assert_eq!(t("e.g. snake_case and C/C++"), ["e.g^", "snakecase^", "and", "C/C"]);
        assert!(contains_word("Uses Kubernetes.", "kubernetes"));
        assert!(!contains_word("x", ""));
        assert_eq!(quote_line("a\n\nb  c\nd", "c d"), Some(3));
        assert_eq!(quote_line("abc", "z"), None);
        assert_eq!(locate("a\n", &["a", "a"]), None, "more than once");
        assert_eq!(locate("a\nb\nc\n", &["a"]), None, "longer than the document");
    }
}
