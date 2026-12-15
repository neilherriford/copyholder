//! `copyholder fit <document>`: measure what is wrong with the layout, ask the model for cuts,
//! keep the cuts a fresh layout proves helpful, and write them as a checked patch.
//! See specs/006-fit-page-limit.

pub mod answer;
pub mod checks;
pub mod measure;
pub mod patterns;
pub mod rounds;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use measure::{Measure, Problem};
use patterns::Pattern;
use rounds::{Cut, Draft, State, Verdict};

use crate::error::Error;
use crate::layout::faces::Fonts;
use crate::review::config::ReviewConfig;
use crate::review::consent::{self, ConsentRecord};
use crate::review::prompt::{self, Prompt};
use crate::review::sources::{NeverUse, never_use_items};
use crate::review::{Env, ask_model, patch as review_patch, provider};
use crate::template::lookup::Locations;
use crate::workspace::{BANK_DIR, Workspace};

/// At most this many requests (FR-007).
pub const ROUNDS: usize = 3;

/// At most this many candidates are listed.
const CANDIDATES: usize = 20;

/// The result of a `fit` run (data-model.md `Outcome`).
#[derive(Debug, Clone)]
pub struct Outcome {
    pub before: Measure,
    pub after: Measure,
    pub limit: Option<usize>,
    pub observations: Vec<String>,
    pub cuts: Vec<Cut>,
    pub patch: Option<PathBuf>,
    /// Shown on stderr: skipped keep-on-page rules.
    pub warnings: Vec<String>,
    /// Whether anything was sent.
    pub sent: bool,
}

impl Outcome {
    #[must_use]
    pub fn kept(&self) -> Vec<&Cut> {
        self.cuts.iter().filter(|c| c.is_kept()).collect()
    }

    /// Lines still over the limit, if any.
    #[must_use]
    pub fn still_over(&self) -> Option<usize> {
        self.after.over()
    }
}

/// The bank's files, workspace-relative, with their text; none without a bank.
fn bank(root: &Path) -> Result<Vec<(PathBuf, String)>, Error> {
    let dir = root.join(BANK_DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e.eq_ignore_ascii_case("markdown") || e.eq_ignore_ascii_case("md")))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let rel = Path::new(BANK_DIR).join(&n);
            std::fs::read_to_string(root.join(&rel)).map(|t| (rel.clone(), t)).map_err(|source| Error::Read { path: rel, source })
        })
        .collect()
}

/// The request: instructions, NEVER USE and the patterns; then the document, its problems and
/// the candidates (FR-005).
fn render(instructions: &str, never: &[NeverUse], patterns: &[Pattern], draft: &Draft, m: &Measure, dropped: &[&Cut]) -> Prompt {
    let mut system = instructions.trim_end().to_string();
    system.push_str("\n\nNEVER USE:\n");
    if never.is_empty() {
        system.push_str("(nothing listed)\n");
    }
    for n in never {
        let _ = writeln!(system, "- {}", n.item);
    }
    system.push_str(&patterns::render(patterns));
    let mut user = format!("=== document ===\n{}\n=== problems ===\n", draft.text.trim_end());
    for p in m.problems.iter().filter(|p| p.fixable()) {
        let _ = writeln!(user, "- {p}");
    }
    user.push_str("\n=== candidates ===\n");
    let lines: Vec<&str> = draft.text.lines().collect();
    for i in m.items.iter().take(CANDIDATES) {
        let _ = writeln!(user, "{}: ({} lines; to save one, remove more than {} characters) {}", i.line, i.lines, i.last_chars + 5, lines.get(i.line - 1).unwrap_or(&""));
    }
    if !dropped.is_empty() {
        user.push_str("\n=== dropped last round ===\n");
        for c in dropped {
            if let Verdict::Dropped { reason } = &c.verdict {
                let _ = writeln!(user, "- {}: {reason}", one_line(&c.change.find));
            }
        }
    }
    Prompt { system, user }
}

/// What the consent preview lists: the document, and the patterns if there are any.
fn consent_items(doc: &Path, bytes: usize, patterns: &[Pattern]) -> Vec<(String, usize)> {
    let mut items = vec![(doc.display().to_string(), bytes)];
    if !patterns.is_empty() {
        let n = patterns::files(patterns);
        let bytes = patterns.iter().map(|p| p.long.len() + p.short.len()).sum();
        items.push((format!("shortening patterns from {n} bank file{}", plural(n)), bytes));
    }
    items
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// What a kept cut did, as the report and the notes say it. `numbers` are the kept cuts'
/// numbers, so a group can name its other members.
fn describe(cut: &Cut, numbers: &[(usize, &Cut)]) -> String {
    let Verdict::Kept { saved, fixes, group } = &cut.verdict else { return String::new() };
    let mut s = if *saved > 0 { format!("saves {saved} line{}", plural(*saved)) } else { String::new() };
    if let Some(f) = fixes {
        s = if s.is_empty() { (*f).to_string() } else { format!("{s} ({f})") };
    }
    if let Some(g) = group {
        let members: Vec<usize> = numbers
            .iter()
            .filter(|(_, c)| matches!(&c.verdict, Verdict::Kept { group: Some(h), .. } if h == g))
            .map(|(n, _)| *n)
            .collect();
        let (first, last) = (members.first().copied().unwrap_or(0), members.last().copied().unwrap_or(0));
        let _ = write!(s, " with changes {first}–{last}");
    }
    s
}

fn numbered(outcome: &Outcome) -> Vec<(usize, &Cut)> {
    outcome.kept().into_iter().enumerate().map(|(i, c)| (i + 1, c)).collect()
}

/// The patch: notes (contracts/cli.md "Patch notes"), a blank line, then the diff.
fn build(file: &str, label: &str, old: &str, new: &str, outcome: &Outcome) -> String {
    let mut out = format!("copyholder fit of {file}: {label}\n");
    let numbers = numbered(outcome);
    for (n, c) in &numbers {
        let _ = writeln!(out, "{n}. line {}: {}. Reason: {}", c.line.unwrap_or(1), describe(c, &numbers), one_line(&c.change.reason));
    }
    out.push('\n');
    let diff = similar::TextDiff::from_lines(old, new);
    let _ = write!(out, "{}", diff.unified_diff().context_radius(3).header(&format!("a/{file}"), &format!("b/{file}")));
    out
}

/// Runs `fit` on `document` (spec FR-001–FR-010). The document is never changed.
///
/// # Errors
/// Any [`Error`] from the document, its template, config, consent, the provider, or the
/// patch. Still being over the limit is not an error here; see [`Outcome::still_over`].
pub fn fit(document: &Path, env: &mut Env<'_>) -> Result<Outcome, Error> {
    // 1. Measure, with the same layout `render` makes.
    let doc = std::fs::canonicalize(document).map_err(|source| Error::Read { path: document.to_path_buf(), source })?;
    let doc_dir = doc.parent().unwrap_or(Path::new("/"));
    let original = std::fs::read_to_string(&doc).map_err(|source| Error::Read { path: document.to_path_buf(), source })?;
    let locations = Locations { project: Locations::discover(doc_dir).project, user: env.user_dir.clone() };
    let fonts = Fonts::load();
    let (first_doc, template, first) = measure::layout(document, &original, &locations, &fonts)?;
    let (limit, rules) = (template.settings.page_limit, template.settings.keep_on_page.clone());
    let measure_text = |text: &str| -> Result<Measure, Error> {
        let (d, _, l) = measure::layout(document, text, &locations, &fonts)?;
        Ok(measure::measure(&l, &d, limit, &rules))
    };
    let before = measure::measure(&first, &first_doc, limit, &rules);
    let warnings: Vec<String> =
        before.problems.iter().filter(|p| matches!(p, Problem::RuleSkipped { .. })).map(ToString::to_string).collect();
    let mut outcome = Outcome {
        before: before.clone(),
        after: before.clone(),
        limit,
        observations: Vec::new(),
        cuts: Vec::new(),
        patch: None,
        warnings,
        sent: false,
    };
    // 2. Nothing to fix: no config, consent or request (US6).
    if !before.fixable() {
        return Ok(outcome);
    }
    // 3. Config, provider, bank; checked before consent is asked.
    let root = Workspace::discover(doc_dir).root;
    let config = ReviewConfig::load(&locations)?;
    let instructions = prompt::instructions(&locations, "fit")?;
    let bank = bank(&root)?;
    let never: Vec<NeverUse> = bank
        .iter()
        .flat_map(|(rel, text)| never_use_items(text).1.into_iter().map(|item| NeverUse { item, file: rel.clone() }))
        .collect();
    let patterns: Vec<Pattern> = bank.iter().flat_map(|(rel, text)| patterns::parse(rel, text)).collect();
    let model = provider(&config, env)?;
    let too_large = |p: &Prompt| {
        let estimate = (p.system.len() + p.user.len()).div_ceil(3);
        if estimate > config.input_limit() { Err(Error::TooLarge { estimate, limit: config.input_limit() }) } else { Ok(()) }
    };
    let mut state = State { draft: Draft::new(&original), measure: before.clone(), groups: 0 };
    too_large(&render(&instructions, &never, &patterns, &state.draft, &state.measure, &[]))?;
    // 4. Consent, shared with review (FR-010).
    let doc_rel = doc.strip_prefix(&root).unwrap_or(&doc).to_path_buf();
    let items = consent_items(&doc_rel, original.len(), &patterns);
    let preview = consent::preview_items("fit", config.provider, &config.model, &items);
    let record = ConsentRecord { workspace: root.clone(), provider: config.provider, model: config.model.clone() };
    consent::ensure(&env.consent_store, &record, &preview, env.yes, env.ask)?;
    model.prepare()?;
    // 5. Rounds (research R5).
    let mut last = 0;
    for round in 1..=ROUNDS {
        if !state.measure.fixable() {
            break;
        }
        let dropped: Vec<&Cut> = outcome.cuts[last..].iter().filter(|c| !c.is_kept()).collect();
        let rendered = render(&instructions, &never, &patterns, &state.draft, &state.measure, &dropped);
        last = outcome.cuts.len();
        too_large(&rendered)?;
        let waiting = format!("round {round}: sent {} to {}; waiting for the answer", doc_rel.display(), model.label());
        let answer = ask_model(model.as_ref(), &rendered, &answer::schema(), answer::parse, env.progress, &waiting)?;
        outcome.sent = true;
        let n = answer.changes.len();
        env.progress.step(&if n == 0 {
            format!("round {round}: the model suggested no cuts")
        } else {
            format!("round {round}: the model suggested {n} cut{}; laying each out again", plural(n))
        });
        if round == 1 {
            outcome.observations = answer.observations;
        }
        let statics = checks::check(&answer.changes, &state.draft.text, &patterns, &never);
        outcome.cuts.extend(rounds::run(&mut state, &answer.changes, &statics, round, &measure_text));
        // No suggestions means the next request would get none either.
        if n == 0 {
            break;
        }
    }
    outcome.after = state.measure;
    // 6. The patch.
    if outcome.cuts.iter().any(Cut::is_kept) {
        let file = doc.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let text = build(&file, &model.label(), &original, &state.draft.text, &outcome);
        review_patch::check(&file, &original, &state.draft.text, &text)?;
        outcome.patch = Some(review_patch::write(&doc, &text, "fit")?);
    }
    Ok(outcome)
}

/// The stdout report (contracts/cli.md "Output"). `document` is the path as given.
#[must_use]
pub fn report(outcome: &Outcome, document: &Path) -> String {
    if outcome.before.problems.iter().all(|p| !p.fixable() && !matches!(p, Problem::Placement { .. })) {
        return "already fits\n".into();
    }
    let mut out = format!("before: {}\n", outcome.before.summary(outcome.limit));
    if !outcome.before.fixable() {
        out.push_str("nothing cuts can fix\n");
        return out;
    }
    let mut section = |title: &str, items: &[String]| {
        if !items.is_empty() {
            let _ = writeln!(out, "{title}:");
            for i in items {
                let _ = writeln!(out, "  {}", i.trim());
            }
        }
    };
    section("observations", &outcome.observations);
    let numbers = numbered(outcome);
    let changes: Vec<String> =
        numbers.iter().map(|(n, c)| format!("{n}. line {}: {}", c.line.unwrap_or(1), describe(c, &numbers))).collect();
    section("changes", &changes);
    let dropped: Vec<String> = outcome
        .cuts
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match (&c.verdict, c.line) {
            (Verdict::Dropped { reason }, Some(l)) => Some(format!("- line {l}: {reason}")),
            (Verdict::Dropped { reason }, None) => Some(format!("- change {}: {reason}", i + 1)),
            (Verdict::Kept { .. }, _) => None,
        })
        .collect();
    section("dropped", &dropped);
    let _ = writeln!(out, "after: {}", outcome.after.summary(outcome.limit));
    match &outcome.patch {
        Some(path) => {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let dir = document.parent().filter(|d| !d.as_os_str().is_empty() && *d != Path::new("."));
            let (shown, apply) = match dir {
                Some(d) => {
                    let shown = d.join(&name).display().to_string();
                    (shown.clone(), format!("-C {} {shown}", d.display()))
                }
                None => (name.clone(), name.clone()),
            };
            let n = numbers.len();
            let _ = writeln!(out, "wrote {name} ({n} change{})", plural(n));
            let _ = writeln!(out, "  view:  copyholder view {shown}\n  apply: copyholder apply {apply}");
        }
        None => out.push_str("no cuts helped\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::answer::tests::answer_json;
    use super::measure::tests::{FRONT, LONG};
    use super::*;
    use crate::review::consent::tests::Scripted;
    use crate::review::progress::tests::Recorded;
    use crate::review::provider::tests::{Fake, no_sleep, ok};
    use crate::review::sources::tests::workspace;

    const OLLAMA: &str = "[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\n";
    const BULLETS: &str = "# Bullets\n\n- Foo.\n\n## Shortening patterns\n\n| Long | Short |\n|---|---|\n| in order to | to |\n\n## NEVER USE\n\n- Kubernetes\n";

    fn para(i: usize) -> String {
        format!("Qux{i} {LONG}")
    }

    /// A resume of jobs with distinct paragraphs, just over its limit.
    fn over() -> (String, usize) {
        for n in 30..80 {
            let body: String = (0..n).map(|i| if i % 4 == 0 { format!("## Qux{i} Corp\n\n") } else { String::new() } + &para(i) + "\n\n").collect();
            let text = format!("{FRONT}# Experience\n\n{body}");
            let m = measure::tests::measured(&text, &[]);
            if let Some(lines) = m.over() {
                return (text, lines);
            }
        }
        panic!("never over");
    }

    fn cut(i: usize) -> (String, String) {
        (para(i), para(i).replacen("Lorem ipsum dolor sit amet, ", "", 1))
    }

    /// The 1-based line of paragraph `i`.
    fn line_of(text: &str, i: usize) -> usize {
        text.lines().position(|l| l == para(i)).unwrap() + 1
    }

    fn setup(doc: &str) -> (tempfile::TempDir, PathBuf) {
        let root = workspace(&[
            ("bank/bullets.markdown", BULLETS),
            ("qux-corp/eng/resume.markdown", doc),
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
        fit(doc, &mut env)
    }

    fn yes() -> Scripted {
        Scripted { terminal: true, answer: true, asked: 0 }
    }

    fn changes(list: &[(String, String)]) -> String {
        let refs: Vec<(&str, &str)> = list.iter().map(|(f, r)| (f.as_str(), r.as_str())).collect();
        answer_json(&refs)
    }

    #[test]
    fn writes_a_patch_that_fits_and_changes_nothing() {
        let (text, lines) = over();
        let (root, doc) = setup(&text);
        let mut list: Vec<(String, String)> = (0..=lines).map(cut).collect();
        list.push((para(lines + 1), para(lines + 1).replace("Lorem", "Kubernetes")));
        list.push((para(lines + 2), para(lines + 2).replacen("Lorem ipsum", "", 1)));
        let t = Fake::new(vec![show(), chat(&changes(&list)), chat(&answer_json(&[]))]);
        let mut ask = yes();
        let out = run(&doc, &t, &mut ask, root.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), text, "SC-001");
        assert_eq!(ask.asked, 1);
        assert_eq!(out.before.over(), Some(lines));
        assert_eq!(out.after.over(), None, "{}", report(&out, Path::new("resume.markdown")));
        assert!(out.kept().len() > lines);
        let patch = out.patch.clone().unwrap();
        assert_eq!(patch.file_name().unwrap(), "resume.fit.patch");
        let p = std::fs::read_to_string(&patch).unwrap();
        assert!(p.starts_with(&format!("copyholder fit of resume.markdown: ollama qwen\n1. line {}: saves 1 line. Reason: shorter\n", line_of(&text, 0))), "{p}");
        assert!(!p.contains("Kubernetes"));

        // The patch applies (SC-002) and the patched copy renders within the limit (SC-003).
        let copy = tempfile::tempdir().unwrap();
        std::fs::write(copy.path().join("resume.markdown"), &text).unwrap();
        let options = crate::patch::apply::ApplyOptions { directory: Some(copy.path().into()), ..Default::default() };
        crate::patch::apply::apply(&p, "p", &options).unwrap();
        crate::render::render_with(&copy.path().join("resume.markdown"), &mut crate::render::tests::ctx()).unwrap();
        let git = std::process::Command::new("git").args(["apply", "--check"]).arg(&patch).current_dir(doc.parent().unwrap()).status();
        if let Ok(status) = git {
            assert!(status.success(), "git apply --check");
        }

        // What was sent, and the report.
        let user = t.body(1)["messages"][1]["content"].as_str().unwrap().to_string();
        assert!(user.starts_with("=== document ===\n+++\n") && user.contains("=== problems ===\n- ") && user.contains("=== candidates ===\n") && user.contains(" lines; to save one, remove more than "), "{user}");
        let system = t.body(1)["messages"][0]["content"].as_str().unwrap().to_string();
        assert!(system.contains("NEVER USE:\n- Kubernetes\n") && system.contains("- \"in order to\" → \"to\""), "{system}");
        let r = report(&out, Path::new("qux-corp/eng/resume.markdown"));
        assert!(r.starts_with(&format!("before: {lines} line")), "{r}");
        assert!(r.contains(&format!("  - line {}: \"Kubernetes\" isn't in the line it replaces", line_of(&text, lines + 1))), "{r}");
        assert!(r.contains("\nafter: fits in 2 pages"), "{r}");
        assert!(r.ends_with("  apply: copyholder apply -C qux-corp/eng qux-corp/eng/resume.fit.patch\n"), "{r}");

        // A second run takes the next free name.
        let t = Fake::new(vec![show(), chat(&changes(&list)), chat(&answer_json(&[]))]);
        let out = run(&doc, &t, &mut yes(), root.path()).unwrap();
        assert_eq!(out.patch.unwrap().file_name().unwrap(), "resume.fit-2.patch");
    }

    #[test]
    fn the_preview_lists_the_document_and_the_patterns() {
        let p = |file: &str| Pattern { long: "in order to".into(), short: "to".into(), saved: None, file: file.into() };
        let items = consent_items(Path::new("qux/eng/resume.markdown"), 900, &[p("bank/a.markdown"), p("bank/b.markdown")]);
        assert_eq!(items, [("qux/eng/resume.markdown".to_string(), 900), ("shortening patterns from 2 bank files".to_string(), 26)]);
        assert_eq!(consent_items(Path::new("r.markdown"), 1, &[]).len(), 1);
    }

    #[test]
    fn already_fits_sends_nothing_and_asks_nothing() {
        let (root, doc) = setup(&format!("{FRONT}# Profile\n\n- Foo bar.\n"));
        std::fs::remove_file(root.path().join(".copyholder/config.toml")).unwrap();
        let t = Fake::new(vec![]);
        let mut ask = yes();
        let out = run(&doc, &t, &mut ask, root.path()).unwrap();
        assert_eq!((t.count(), ask.asked, out.patch.clone(), out.sent), (0, 0, None, false));
        assert_eq!(report(&out, Path::new("resume.markdown")), "already fits\n");
    }

    #[test]
    fn nothing_kept_is_still_over_with_no_patch() {
        let (text, lines) = over();
        let (root, doc) = setup(&text);
        let useless = changes(&[(para(0), para(0).replace("Lorem", "Kubernetes"))]);
        let t = Fake::new(vec![show(), chat(&useless), chat(&answer_json(&[]))]);
        let out = run(&doc, &t, &mut yes(), root.path()).unwrap();
        assert_eq!((out.still_over(), out.patch.clone()), (Some(lines), None));
        let r = report(&out, Path::new("resume.markdown"));
        assert!(r.contains(&format!("dropped:\n  - line {}: ", line_of(&text, 0))) && r.ends_with("no cuts helped\n"), "{r}");
        assert_eq!(t.count(), 3, "a second round, then none after no suggestions");
        let user = t.body(2)["messages"][1]["content"].as_str().unwrap().to_string();
        assert!(user.contains(&format!("=== dropped last round ===\n- {}: \"Kubernetes\" isn't in the line it replaces\n", para(0))), "{user}");
    }

    #[test]
    fn a_kept_cut_moves_the_first_job_back_to_page_one() {
        // Profile paragraphs push Experience's first job onto page 2; cutting them brings it back.
        let profile = |n: usize| (0..n).map(|i| para(i) + "\n\n").collect::<String>();
        let job: String = (50..56).map(|i| para(i) + "\n\n").collect();
        let text = (5..20)
            .map(|n| format!("{FRONT}# Profile\n\n{}# Experience\n\n## Corge Systems\n\n{job}## Grault\n\n- Foo.\n", profile(n)))
            .find(|t| measure::tests::measured(t, &[crate::template::schema::KeepOnPage { heading: "Experience".into(), child: Some(1), page: 1 }]).placement() == 1)
            .unwrap();
        let (root, doc) = setup(&text);
        let template = crate::template::lookup::BUILTINS.iter().find(|(n, _)| *n == "resume").unwrap().1;
        std::fs::create_dir_all(root.path().join(".copyholder/templates")).unwrap();
        std::fs::write(
            root.path().join(".copyholder/templates/resume.toml"),
            format!("{template}\n[[keep_on_page]]\nheading = \"Experience\"\nchild = 1\npage = 1\n\n[[keep_on_page]]\nheading = \"Projects\"\npage = 1\n"),
        )
        .unwrap();
        let list: Vec<(String, String)> = (0..20).filter(|&i| text.contains(&para(i))).map(cut).collect();
        let t = Fake::new(vec![show(), chat(&changes(&list)), chat(&answer_json(&[])), chat(&answer_json(&[]))]);
        let out = run(&doc, &t, &mut yes(), root.path()).unwrap();
        assert_eq!(out.before.placement(), 1);
        assert_eq!(out.after.placement(), 0, "{}", report(&out, Path::new("resume.markdown")));
        assert_eq!(out.warnings, ["keep-on-page heading \"Projects\" isn't in the document"]);
        assert!(report(&out, Path::new("resume.markdown")).contains("ends on page 2, not 1"));
    }

    fn kept(line: usize, saved: usize, group: Option<usize>) -> Cut {
        Cut { change: answer::Change { find: "a".into(), replace: "b".into(), reason: "r".into() }, round: 1, verdict: Verdict::Kept { saved, fixes: None, group }, line: Some(line) }
    }

    fn outcome(before: Measure, cuts: Vec<Cut>) -> Outcome {
        Outcome { after: Measure::default(), before, limit: Some(2), observations: Vec::new(), cuts, patch: Some("x/resume.fit.patch".into()), warnings: Vec::new(), sent: true }
    }

    #[test]
    fn groups_and_unmatched_changes_in_the_report_and_notes() {
        let over = Measure { lines_used: 90, problems: vec![Problem::Over { lines: 2, limit: 2 }], items: Vec::new() };
        let mut unmatched = kept(0, 0, None);
        unmatched.line = None;
        unmatched.verdict = Verdict::Dropped { reason: "doesn't match the document".into() };
        let o = outcome(over, vec![kept(14, 1, None), kept(20, 1, Some(1)), unmatched, kept(25, 1, Some(1))]);
        let r = report(&o, Path::new("resume.markdown"));
        assert!(r.contains("changes:\n  1. line 14: saves 1 line\n  2. line 20: saves 1 line with changes 2–3\n  3. line 25: saves 1 line with changes 2–3\n"), "{r}");
        assert!(r.contains("dropped:\n  - change 3: doesn't match the document\n"), "{r}");
        assert!(r.ends_with("wrote resume.fit.patch (3 changes)\n  view:  copyholder view resume.fit.patch\n  apply: copyholder apply resume.fit.patch\n"), "{r}");
        let notes = build("resume.markdown", "ollama qwen", "a\n", "b\n", &o);
        assert!(notes.contains("\n3. line 25: saves 1 line with changes 2–3. Reason: r\n"), "{notes}");
    }

    #[test]
    fn only_unfixable_problems_send_nothing() {
        let m = Measure { lines_used: 90, problems: vec![Problem::Placement { heading: "\"Qux\"".into(), page: 1, ends_on: 3, too_long: true }], items: Vec::new() };
        let r = report(&outcome(m, Vec::new()), Path::new("resume.markdown"));
        assert_eq!(r, "before: fits in 2 pages; \"Qux\" ends on page 3, not 1 (it is too long for one page; cuts can't fix this)\nnothing cuts can fix\n");
    }

    #[test]
    fn the_request_says_when_nothing_is_never_used() {
        let p = render("Cut.", &[], &[], &Draft::new("x\n"), &Measure::default(), &[]);
        assert!(p.system.ends_with("NEVER USE:\n(nothing listed)\n"), "{}", p.system);
        assert!(!p.user.contains("dropped last round"));
    }

    #[test]
    fn a_request_over_the_input_limit_is_refused_before_sending() {
        let (text, _) = over();
        let (root, doc) = setup(&text);
        std::fs::write(root.path().join(".copyholder/config.toml"), format!("{OLLAMA}context = 2048\n")).unwrap();
        let t = Fake::new(vec![show()]);
        let mut ask = yes();
        let e = run(&doc, &t, &mut ask, root.path()).unwrap_err();
        assert!(matches!(e, Error::TooLarge { .. }), "{e}");
        assert_eq!(ask.asked, 0, "checked before consent");
    }
}
