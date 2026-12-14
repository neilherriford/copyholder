//! `copyholder bank <document>`: suggest the document's new wording for the bank, as a checked
//! patch. See specs/005-bank-backport.

pub mod answer;
pub mod candidates;
pub mod checks;
pub mod edit;

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use answer::{BankChange, BankFile, Kind};
use candidates::Candidate;
use checks::{Checked, Rules, Verdict};
use edit::Texts;

use crate::error::Error;
use crate::review::config::ReviewConfig;
use crate::review::consent::{self, ConsentRecord};
use crate::review::prompt::{self, Prompt};
use crate::review::sources::{SourceKind, Sources};
use crate::review::{Env, ask_model, patch as review_patch, provider};
use crate::template::lookup::Locations;
use crate::workspace::Workspace;

/// The bank resume: it counts when finding candidates, but isn't sent or changed.
const BANK_RESUME: &str = "bank/resume.markdown";

/// The result of a `bank` run (data-model.md `Outcome`).
#[derive(Debug, Clone)]
pub struct Outcome {
    pub observations: Vec<String>,
    /// How many candidate lines were found (and sent, if any).
    pub candidates: usize,
    pub checked: Vec<Checked>,
    pub patch: Option<PathBuf>,
    pub warnings: Vec<String>,
    /// The workspace root.
    pub root: PathBuf,
}

impl Outcome {
    #[must_use]
    pub fn kept(&self) -> Vec<&Checked> {
        self.checked.iter().filter(|c| c.is_kept()).collect()
    }
}

/// The request: the bank (without its resume), NEVER USE, and the numbered candidates.
fn render(instructions: &str, sources: &Sources, candidates: &[Candidate]) -> Prompt {
    let mut system = instructions.trim_end().to_string();
    system.push_str("\n\nNEVER USE:\n");
    if sources.never_use.is_empty() {
        system.push_str("(nothing listed)\n");
    }
    for n in &sources.never_use {
        let _ = writeln!(system, "- {}", n.item);
    }
    let mut user = String::new();
    for s in sent_bank(sources) {
        let _ = writeln!(user, "=== {} (bank) ===", s.path.display());
        user.push_str(s.text.trim_end());
        user.push_str("\n\n");
    }
    user.push_str("=== candidates ===\n");
    for c in candidates {
        let _ = writeln!(user, "{}: {}", c.line, c.text);
    }
    Prompt { system, user }
}

fn bank_sources(sources: &Sources) -> impl Iterator<Item = &crate::review::sources::Source> {
    sources.all.iter().filter(|s| matches!(s.kind, SourceKind::Bank | SourceKind::WorkHistory))
}

fn sent_bank(sources: &Sources) -> impl Iterator<Item = &crate::review::sources::Source> {
    bank_sources(sources).filter(|s| s.path != Path::new(BANK_RESUME))
}

/// The target files as they are on disk (`None` when missing).
fn targets(root: &Path) -> Result<Texts, Error> {
    BankFile::ALL
        .iter()
        .map(|&f| {
            let rel = Path::new("bank").join(f.file_name());
            match std::fs::read_to_string(root.join(&rel)) {
                Ok(text) => Ok((f, Some(text))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((f, None)),
                Err(source) => Err(Error::Read { path: rel, source }),
            }
        })
        .collect()
}

/// For each kept change, the line of the old file its note points at: the replaced item for a
/// rewrite, or the old line an insertion follows plus one, as `apply -i` numbers its blocks.
fn note_line(old: Option<&str>, new: &str, change: &BankChange) -> usize {
    let old = old.unwrap_or_default();
    if change.kind == Kind::Rewrite {
        return old.lines().position(|l| l.trim_end() == change.replaces.trim_end()).map_or(1, |i| i + 1);
    }
    let diff = similar::TextDiff::from_lines(old, new);
    let mut old_seen = 0;
    for c in diff.iter_all_changes() {
        match c.tag() {
            similar::ChangeTag::Insert if c.value().trim_end() == change.line.trim_end() => return old_seen + 1,
            similar::ChangeTag::Insert => {}
            _ => old_seen += 1,
        }
    }
    old_seen + 1
}

fn describe(change: &BankChange, new_heading: bool) -> String {
    let mut s = match change.kind {
        Kind::Rewrite => "rewrite".to_string(),
        Kind::New if change.heading.trim().is_empty() => "new".to_string(),
        Kind::New => format!("new under \"{}\"", change.heading.trim()),
    };
    if new_heading {
        s.push_str(" (new heading)");
    }
    s
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The patch: notes (contracts/cli.md "Patch notes"), a blank line, then the diffs.
fn build(document: &Path, label: &str, texts: &Texts, new: &BTreeMap<BankFile, String>, kept: &[&Checked]) -> String {
    let mut out = format!("copyholder bank of {}: {label}\n", document.display());
    for (i, c) in kept.iter().enumerate() {
        let ch = &c.change;
        let new_heading = matches!(c.verdict, Verdict::Kept { new_heading: true });
        let old = texts.get(&ch.file).and_then(Option::as_deref);
        let line = new.get(&ch.file).map_or(1, |n| note_line(old, n, ch));
        let _ = writeln!(
            out,
            "{}. bank/{} line {line}: {}, from document line {} (\"{}\"). Reason: {}",
            i + 1,
            ch.file.file_name(),
            describe(ch, new_heading),
            ch.candidate,
            one_line(&ch.quote),
            one_line(&ch.reason)
        );
    }
    out.push('\n');
    out.push_str(&edit::diff(texts, new));
    out
}

/// Runs `bank` on `document`: candidates, consent, the model, the checks, then the patch.
///
/// # Errors
/// Any [`Error`] from gathering, config, consent, the provider, or the patch.
pub fn bank(document: &Path, env: &mut Env<'_>) -> Result<Outcome, Error> {
    // 1. The workspace, the sources and the candidates.
    let doc = std::fs::canonicalize(document).map_err(|source| Error::Read { path: document.to_path_buf(), source })?;
    let doc_dir = doc.parent().unwrap_or(Path::new("/"));
    let root = Workspace::discover(doc_dir).root;
    let sources = Sources::gather(&root, &doc)?;
    let found = candidates::find(&sources.document().text, bank_sources(&sources).map(|s| s.text.as_str()));
    let mut outcome = Outcome {
        observations: Vec::new(),
        candidates: found.len(),
        checked: Vec::new(),
        patch: None,
        warnings: sources.warnings.clone(),
        root: root.clone(),
    };
    // 2. Nothing new: no config, consent or request needed (SC-004).
    if found.is_empty() {
        return Ok(outcome);
    }
    // 3. Config, provider and prompt, checked before consent is asked.
    let locations = Locations { project: Locations::discover(doc_dir).project, user: env.user_dir.clone() };
    let config = ReviewConfig::load(&locations)?;
    let instructions = prompt::instructions(&locations, "bank")?;
    let rendered = render(&instructions, &sources, &found);
    let size = rendered.system.len() + rendered.user.len();
    let estimate = size.div_ceil(3);
    if estimate > config.input_limit() {
        return Err(Error::TooLarge { estimate, limit: config.input_limit() });
    }
    let model = provider(&config, env)?;
    // 4. Consent, shared with review (FR-008).
    let doc_rel = sources.document().path.clone();
    let candidate_bytes: usize = found.iter().map(|c| c.text.len()).sum();
    let bank: Vec<_> = sent_bank(&sources).collect();
    let items = [
        (format!("{} candidate line{} from {}", found.len(), if found.len() == 1 { "" } else { "s" }, doc_rel.display()), candidate_bytes),
        (consent::bank_label(bank.len()), bank.iter().map(|s| s.text.len()).sum()),
    ];
    let preview = consent::preview_items("bank", config.provider, &config.model, &items);
    let record = ConsentRecord { workspace: root.clone(), provider: config.provider, model: config.model.clone() };
    consent::ensure(&env.consent_store, &record, &preview, env.yes, env.ask)?;
    // 5. Send and parse.
    model.prepare()?;
    #[allow(clippy::cast_precision_loss)] // sizes far below 2^52 bytes
    let kb = size as f64 / 1024.0;
    let waiting = format!("sent {} candidate line{} ({kb:.1} KB with the bank) to {}; waiting for the answer", found.len(), if found.len() == 1 { "" } else { "s" }, model.label());
    let answer = ask_model(model.as_ref(), &rendered, &answer::schema(), answer::parse, env.progress, &waiting)?;
    let n = answer.changes.len();
    env.progress.step(&format!("the model suggested {n} change{}; checking {}", if n == 1 { "" } else { "s" }, if n == 1 { "it" } else { "them" }));
    // 6. Check each change.
    let texts = targets(&root)?;
    let job = sources.all.iter().find(|s| s.kind == SourceKind::Job).map_or("", |s| s.text.as_str());
    let rules = Rules {
        candidates: &found,
        texts: &texts,
        bank: bank_sources(&sources).map(|s| s.text.as_str()).collect(),
        job,
        never_use: &sources.never_use,
        folder: sources.folder_words.iter().map(String::as_str).collect::<HashSet<_>>(),
    };
    outcome.checked = checks::check(&answer.changes, &rules);
    outcome.observations = answer.observations;
    // 7. The patch.
    let kept: Vec<&Checked> = outcome.checked.iter().filter(|c| c.is_kept()).collect();
    if !kept.is_empty() {
        let changes: Vec<&BankChange> = kept.iter().map(|c| &c.change).collect();
        let new = edit::apply(&texts, &changes);
        let text = build(&doc_rel, &model.label(), &texts, &new, &kept);
        edit::check(&texts, &text, &new)?;
        outcome.patch = Some(review_patch::write(&doc, &text, "bank")?);
    }
    Ok(outcome)
}

/// `to` relative to `from`, both absolute; `.` when they are the same.
#[must_use]
pub fn relative(from: &Path, to: &Path) -> PathBuf {
    let (f, t): (Vec<Component>, Vec<Component>) = (from.components().collect(), to.components().collect());
    let common = f.iter().zip(&t).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return to.to_path_buf();
    }
    let mut out: PathBuf = std::iter::repeat_n(Component::ParentDir, f.len() - common).collect();
    out.extend(&t[common..]);
    if out.as_os_str().is_empty() { PathBuf::from(".") } else { out }
}

/// The stdout report (contracts/cli.md "Output"). `document` is the path as given; `root` is
/// the workspace root relative to the current folder.
#[must_use]
pub fn report(outcome: &Outcome, document: &Path, root: &Path) -> String {
    let mut out = String::new();
    let mut section = |title: &str, items: &[String]| {
        if !items.is_empty() {
            let _ = writeln!(out, "{title}:");
            for i in items {
                let _ = writeln!(out, "  {}", i.trim());
            }
        }
    };
    section("observations", &outcome.observations);
    let kept = outcome.kept();
    let changes: Vec<String> = kept
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let new_heading = matches!(c.verdict, Verdict::Kept { new_heading: true });
            format!("{}. bank/{}: {}, from line {}", i + 1, c.change.file.file_name(), describe(&c.change, new_heading), c.change.candidate)
        })
        .collect();
    section("changes", &changes);
    let dropped: Vec<String> = outcome
        .checked
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match &c.verdict {
            Verdict::Dropped { reason } if c.change.candidate > 0 => Some(format!("- line {}: {reason}", c.change.candidate)),
            Verdict::Dropped { reason } => Some(format!("- change {}: {reason}", i + 1)),
            Verdict::Kept { .. } => None,
        })
        .collect();
    section("dropped", &dropped);
    match &outcome.patch {
        Some(path) => {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let shown = match document.parent().filter(|d| !d.as_os_str().is_empty() && *d != Path::new(".")) {
                Some(d) => d.join(&name).display().to_string(),
                None => name.clone(),
            };
            let n = kept.len();
            let _ = writeln!(out, "wrote {name} ({n} change{})", if n == 1 { "" } else { "s" });
            let _ = writeln!(out, "  view:  copyholder view {shown}\n  apply: copyholder apply -C {} {shown}", root.display());
        }
        None => out.push_str("nothing to bank\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::answer::tests::{answer_json, change_json};
    use super::*;
    use crate::review::consent::tests::Scripted;
    use crate::review::progress::tests::Recorded;
    use crate::review::provider::tests::{Fake, no_sleep, ok};
    use crate::review::sources::tests::workspace;

    const BULLETS: &str = "# Bullets\n\n## Qux Corp\n\n- Built the payments ledger.\n- Mentored engineers.\n\n## NEVER USE\n\n- Kubernetes\n";
    const PROFILES: &str = "# Profiles\n\n- Backend engineer.\n\n## NEVER USE\n";
    const HISTORY: &str = "# Work History\n\n## Qux Corp, 1975--1980\n\n- Ledger team.\n\n## NEVER USE\n";
    const RESUME: &str = "+++\ntype = \"resume\"\n+++\n# Foo Bar\n\n- Backend engineer.\n\n## Qux Corp\n\n- Built the payments ledger.\n- Mentored engineers.\n";
    const DOC: &str = "+++\ntype = \"resume\"\n+++\n# Foo Bar\n\n- Backend engineer who reconciles to the cent.\n\n## Qux Corp\n\n- Built the payments ledger.\n- Mentored four engineers through on-call.\n- Ran Kafka for payments.\n- Wrote the Kubernetes runbooks.\n";
    const OLLAMA: &str = "[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\n";

    fn setup(doc: &str) -> (tempfile::TempDir, PathBuf) {
        let root = workspace(&[
            ("bank/bullets.markdown", BULLETS),
            ("bank/profiles.markdown", PROFILES),
            ("bank/work-history.markdown", HISTORY),
            ("bank/resume.markdown", RESUME),
            ("qux-corp/eng/resume.markdown", doc),
            ("qux-corp/eng/jd.markdown", "Wanted: Kafka, Kubernetes.\n"),
            (".copyholder/config.toml", OLLAMA),
        ]);
        let doc = root.path().join("qux-corp/eng/resume.markdown");
        (root, doc)
    }

    fn show() -> Result<crate::review::provider::HttpResponse, String> {
        ok(&json!({ "model_info": { "q.context_length": 262_144 } }).to_string())
    }

    fn chat(answer: &str) -> Result<crate::review::provider::HttpResponse, String> {
        ok(&json!({ "message": { "content": answer }, "done_reason": "stop", "prompt_eval_count": 500 }).to_string())
    }

    fn run(doc: &Path, t: &Fake, ask: &mut Scripted, root: &Path) -> Result<Outcome, Error> {
        let mut progress = Recorded::default();
        let store = root.join("data/consent.toml");
        let mut env = Env { transport: t, sleep: &no_sleep, var: &|_| None, ask, consent_store: store, yes: false, user_dir: None, progress: &mut progress };
        bank(doc, &mut env)
    }

    fn yes() -> Scripted {
        Scripted { terminal: true, answer: true, asked: 0 }
    }

    fn answer() -> String {
        answer_json(&[
            change_json("profiles", "", "rewrite", "- Backend engineer.", "- Backend engineer who reconciles to the cent.", 6, "Backend engineer who reconciles to the cent."),
            change_json("bullets", "Qux Corp", "rewrite", "- Mentored engineers.", "- Mentored four engineers through on-call.", 11, "Mentored four engineers through on-call."),
            change_json("bullets", "Qux Corp", "new", "", "- Ran Kafka for payments.", 12, "Ran Kafka for payments."),
            change_json("bullets", "Qux Corp", "new", "", "- Wrote the Kubernetes runbooks.", 13, "Wrote the Kubernetes runbooks."),
        ])
    }

    fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        for dir in ["bank", "qux-corp/eng"] {
            let mut names: Vec<_> = std::fs::read_dir(root.join(dir)).unwrap().map(|e| e.unwrap().path()).filter(|p| !p.to_string_lossy().ends_with(".patch")).collect();
            names.sort();
            out.extend(names.into_iter().map(|p| (p.clone(), std::fs::read(p).unwrap())));
        }
        out
    }

    #[test]
    fn writes_a_bank_patch_and_changes_nothing_else() {
        let (root, doc) = setup(DOC);
        let before = snapshot(root.path());
        let t = Fake::new(vec![show(), chat(&answer())]);
        let mut ask = yes();
        let out = run(&doc, &t, &mut ask, root.path()).unwrap();
        assert_eq!(snapshot(root.path()), before, "SC-001");
        assert_eq!((out.candidates, out.kept().len(), ask.asked), (4, 2, 1));
        let patch = out.patch.clone().unwrap();
        assert_eq!(patch.file_name().unwrap(), "resume.bank.patch");
        let text = std::fs::read_to_string(&patch).unwrap();
        assert!(text.starts_with("copyholder bank of qux-corp/eng/resume.markdown: ollama qwen\n1. bank/profiles.markdown line 3: rewrite, from document line 6 (\"Backend engineer who reconciles to the cent.\"). Reason: r\n2. bank/bullets.markdown line 6: rewrite"), "{text}");
        assert!(!text.contains("Kubernetes runbooks") && !text.contains("Kafka"), "SC-003\n{text}");

        // The patch applies from the root, and the rewrite leaves one version (SC-005).
        let options = crate::patch::apply::ApplyOptions { directory: Some(root.path().into()), ..Default::default() };
        crate::patch::apply::apply(&text, "p", &options).unwrap();
        let bullets = std::fs::read_to_string(root.path().join("bank/bullets.markdown")).unwrap();
        assert_eq!(bullets.matches("Mentored").count(), 1, "{bullets}");
        assert!(bullets.contains("- Mentored four engineers through on-call."));

        // What was sent: the bank without its resume, and the candidates only.
        let user = t.body(1)["messages"][1]["content"].as_str().unwrap().to_string();
        assert!(user.contains("=== bank/bullets.markdown (bank) ===") && !user.contains("bank/resume.markdown"), "{user}");
        assert!(user.contains("=== candidates ===\n6: - Backend engineer who reconciles to the cent.\n11: "), "{user}");
        assert!(!user.contains("Built the payments ledger.\n11"), "lines already in the bank are not candidates");
        assert!(!user.contains("Wanted:"), "the job description isn't sent");

        let r = report(&out, Path::new("qux-corp/eng/resume.markdown"), Path::new("."));
        assert_eq!(
            r,
            "observations:\n  o\nchanges:\n  1. bank/profiles.markdown: rewrite, from line 6\n  2. bank/bullets.markdown: rewrite, from line 11\n\
             dropped:\n  - line 12: \"Kafka\" is only in the job description\n  - line 13: contains NEVER USE item \"Kubernetes\" (bank/bullets.markdown)\n\
             wrote resume.bank.patch (2 changes)\n  view:  copyholder view qux-corp/eng/resume.bank.patch\n  apply: copyholder apply -C . qux-corp/eng/resume.bank.patch\n"
        );
    }

    #[test]
    fn a_copy_of_the_bank_resume_sends_nothing_and_asks_nothing() {
        let (root, doc) = setup(RESUME);
        std::fs::remove_file(root.path().join(".copyholder/config.toml")).unwrap();
        let t = Fake::new(vec![]);
        let mut ask = yes();
        let out = run(&doc, &t, &mut ask, root.path()).unwrap();
        assert_eq!((out.candidates, t.count(), ask.asked, out.patch.clone()), (0, 0, 0, None), "SC-004");
        assert_eq!(report(&out, Path::new("resume.markdown"), Path::new("../..")), "nothing to bank\n");
    }

    #[test]
    fn every_change_dropped_writes_nothing() {
        let (root, doc) = setup(DOC);
        let only_bad = answer_json(&[change_json("bullets", "Qux Corp", "new", "", "- Ran Kafka for payments.", 12, "Ran Kafka for payments.")]);
        let t = Fake::new(vec![show(), chat(&only_bad)]);
        let out = run(&doc, &t, &mut yes(), root.path()).unwrap();
        assert_eq!(out.patch, None);
        let r = report(&out, Path::new("resume.markdown"), Path::new("."));
        assert!(r.ends_with("dropped:\n  - line 12: \"Kafka\" is only in the job description\nnothing to bank\n"), "{r}");
    }

    #[test]
    fn a_new_heading_is_reported_and_an_earlier_patch_kept() {
        let (root, doc) = setup(DOC);
        std::fs::write(root.path().join("qux-corp/eng/resume.bank.patch"), "mine").unwrap();
        let a = answer_json(&[change_json("bullets", "Corge Systems", "new", "", "- Reconciled payments to the cent.", 6, "Backend engineer who reconciles to the cent.")]);
        let t = Fake::new(vec![show(), chat(&a)]);
        let out = run(&doc, &t, &mut yes(), root.path()).unwrap();
        assert_eq!(out.patch.clone().unwrap().file_name().unwrap(), "resume.bank-2.patch");
        assert_eq!(std::fs::read_to_string(root.path().join("qux-corp/eng/resume.bank.patch")).unwrap(), "mine");
        let r = report(&out, Path::new("resume.markdown"), Path::new("../.."));
        assert!(r.contains("1. bank/bullets.markdown: new under \"Corge Systems\" (new heading), from line 6"), "{r}");
        assert!(r.ends_with("apply: copyholder apply -C ../.. resume.bank-2.patch\n"), "{r}");
    }

    #[test]
    fn a_malformed_answer_is_asked_once_more_then_fails() {
        let (root, doc) = setup(DOC);
        let t = Fake::new(vec![show(), chat("nonsense"), chat("still nonsense")]);
        let e = run(&doc, &t, &mut yes(), root.path()).unwrap_err();
        assert!(matches!(e, Error::BadAnswer { .. }), "{e}");
        assert_eq!(t.count(), 3);
    }

    #[test]
    fn no_consent_sends_nothing() {
        let (root, doc) = setup(DOC);
        let t = Fake::new(vec![]);
        let e = run(&doc, &t, &mut Scripted { terminal: true, answer: false, asked: 0 }, root.path()).unwrap_err();
        assert!(matches!(e, Error::NoConsent { .. }), "{e}");
        assert_eq!(t.count(), 0);
    }

    #[test]
    fn notes_point_at_the_old_line_apply_i_numbers_blocks_by() {
        let old = "# B\n\n## Q\n\n- a\n- b\n\n## NEVER USE\n";
        let mut c = crate::bank::edit::tests::change(BankFile::Bullets, "Q", Kind::New, "", "- c");
        let new = edit::apply(&BTreeMap::from([(BankFile::Bullets, Some(old.to_string()))]), &[&c]);
        assert_eq!(note_line(Some(old), &new[&BankFile::Bullets], &c), 7);
        c.kind = Kind::Rewrite;
        c.replaces = "- b".into();
        assert_eq!(note_line(Some(old), "", &c), 6);
    }

    #[test]
    fn relative_paths_between_folders() {
        assert_eq!(relative(Path::new("/w"), Path::new("/w")), Path::new("."));
        assert_eq!(relative(Path::new("/w/a/b"), Path::new("/w")), Path::new("../.."));
        assert_eq!(relative(Path::new("/x"), Path::new("/w/sub")), Path::new("../w/sub"));
        assert_eq!(relative(Path::new("/w"), Path::new("/w/sub")), Path::new("sub"));
    }
}
