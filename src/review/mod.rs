//! `copyholder review <document>`: ask a model for changes and write them as a checked patch.
//! See specs/003-review-patch.

pub mod answer;
pub mod checks;
pub mod config;
pub mod consent;
pub mod patch;
pub mod progress;
pub mod prompt;
pub mod provider;
pub mod setup;
pub mod sources;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use checks::{Checked, Verdict};
use config::{Provider as Kind, ReviewConfig};
use consent::{Ask, ConsentRecord};
use progress::Progress;
use provider::anthropic::Anthropic;
use provider::ollama::Ollama;
use provider::{Http, Provider, Reply, Transport};
use sources::Sources;

use crate::error::Error;
use crate::template::lookup::Locations;
use crate::workspace::Workspace;

/// What `review` needs from the outside world; tests supply fakes.
pub struct Env<'a> {
    pub transport: &'a dyn Transport,
    pub sleep: &'a dyn Fn(Duration),
    /// Reads an environment variable (only the one named by `api_key_env`).
    pub var: &'a dyn Fn(&str) -> Option<String>,
    pub ask: &'a mut dyn Ask,
    /// Where consent records are kept, in the user's data folder.
    pub consent_store: PathBuf,
    /// `--yes`.
    pub yes: bool,
    /// The user config folder (the second step of the lookup chain).
    pub user_dir: Option<PathBuf>,
    /// Where progress notes go (stderr in the binary).
    pub progress: &'a mut dyn Progress,
}

/// The result of a review.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub observations: Vec<String>,
    pub actions: Vec<String>,
    pub checked: Vec<Checked>,
    pub patch: Option<PathBuf>,
    pub warnings: Vec<String>,
}

impl Outcome {
    #[must_use]
    pub fn kept(&self) -> Vec<&Checked> {
        self.checked.iter().filter(|c| c.is_kept()).collect()
    }
}

pub(crate) fn provider<'a>(config: &ReviewConfig, env: &Env<'a>) -> Result<Box<dyn Provider + 'a>, Error> {
    let http = |name| Http {
        transport: env.transport,
        sleep: env.sleep,
        provider: name,
        timeout: Duration::from_secs(config.timeout_secs),
    };
    Ok(match config.provider {
        Kind::Ollama => Box::new(Ollama {
            http: http("ollama"),
            url: config.url.clone(),
            model: config.model.clone(),
            context: config.context,
        }),
        Kind::Anthropic => Box::new(Anthropic {
            http: http("anthropic"),
            url: provider::anthropic::URL.into(),
            model: config.model.clone(),
            key: config.key(env.var)?.ok_or_else(|| Error::KeyMissing { var: String::new() })?,
            effort: config.effort,
        }),
    })
}

/// Sends the prompt, asking once more if the answer is truncated or malformed.
/// Sends `prompt`, asking once more if the answer is cut off or doesn't parse.
pub(crate) fn ask_model<T>(
    p: &dyn Provider,
    prompt: &prompt::Prompt,
    schema: &serde_json::Value,
    parse: fn(&str) -> Result<T, String>,
    progress: &mut dyn Progress,
    waiting: &str,
) -> Result<T, Error> {
    let mut problem = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            progress.step(&format!("the answer was unusable ({problem}); asking once more"));
        }
        progress.start(waiting);
        let reply = p.send(prompt, schema);
        progress.finish();
        problem = match reply? {
            Reply::Text(text) => match parse(&text) {
                Ok(a) => return Ok(a),
                Err(e) => e,
            },
            Reply::Truncated => "the answer was cut off at the output limit".into(),
        };
    }
    Err(Error::BadAnswer { message: problem })
}

/// Reviews `document` (spec FR-001–FR-011). Nothing existing is changed; the patch, if any, is
/// a new file beside the document.
///
/// # Errors
/// Any [`Error`] from gathering, config, consent, the provider, or the patch.
pub fn review(document: &Path, env: &mut Env<'_>) -> Result<Outcome, Error> {
    // 1. The workspace.
    let doc = std::fs::canonicalize(document).map_err(|source| Error::Read { path: document.to_path_buf(), source })?;
    let doc_dir = doc.parent().unwrap_or(Path::new("/"));
    let root = Workspace::discover(doc_dir).root;
    // 2. Sources and config.
    let sources = Sources::gather(&root, &doc)?;
    let locations = Locations { project: Locations::discover(doc_dir).project, user: env.user_dir.clone() };
    let config = ReviewConfig::load(&locations)?;
    // 3. Everything that can fail before sending, checked before consent is asked.
    let estimate = sources.size().div_ceil(3);
    if estimate > config.input_limit() {
        return Err(Error::TooLarge { estimate, limit: config.input_limit() });
    }
    let model = provider(&config, env)?;
    let instructions = prompt::instructions(&locations, "review")?;
    // 4. Consent.
    let record = ConsentRecord { workspace: root.clone(), provider: config.provider, model: config.model.clone() };
    let preview = consent::preview(config.provider, &config.model, &sources);
    consent::ensure(&env.consent_store, &record, &preview, env.yes, env.ask)?;
    // 5. Send and parse.
    model.prepare()?;
    #[allow(clippy::cast_precision_loss)] // sizes far below 2^52 bytes
    let kb = sources.size() as f64 / 1024.0;
    let waiting = format!("sent {} files ({kb:.1} KB) to {}; waiting for the answer", sources.all.len(), model.label());
    let rendered = prompt::render(&instructions, &sources);
    let answer = ask_model(model.as_ref(), &rendered, &answer::schema(), answer::parse, env.progress, &waiting)?;
    let n = answer.changes.len();
    env.progress.step(&format!("the model suggested {n} change{}; checking {}", if n == 1 { "" } else { "s" }, if n == 1 { "it" } else { "them" }));
    // 6. Check each change.
    let checked = checks::check(&answer.changes, &sources);
    // 7. The patch.
    let kept: Vec<&Checked> = checked.iter().filter(|c| c.is_kept()).collect();
    let mut written = None;
    if !kept.is_empty() {
        let old = &sources.document().text;
        let new = patch::apply(old, &kept);
        let file = doc.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let text = patch::build(&file, &model.label(), old, &new, &kept);
        patch::check(&file, old, &new, &text)?;
        written = Some(patch::write(&doc, &text, "review")?);
    }
    Ok(Outcome {
        observations: answer.observations,
        actions: answer.actions,
        checked,
        patch: written,
        warnings: sources.warnings,
    })
}

/// The stdout report (contracts/cli.md "Output"). `document` is the path as given, so the
/// apply command works from the same folder.
#[must_use]
pub fn report(outcome: &Outcome, document: &Path) -> String {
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
    section("actions", &outcome.actions);
    let kept = outcome.kept();
    let changes: Vec<String> = kept
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let label = patch::source_label(c).replacen(", reworded bank item", "  [reworded bank item]", 1);
            format!("{}. line {}: {label}", i + 1, c.line().unwrap_or_default())
        })
        .collect();
    section("changes", &changes);
    let dropped: Vec<String> = outcome
        .checked
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match &c.verdict {
            Verdict::Dropped { reason } => Some(match c.line() {
                Some(l) => format!("- line {l}: {reason}"),
                None => format!("- change {}: {reason}", i + 1),
            }),
            Verdict::Kept { .. } => None,
        })
        .collect();
    section("dropped", &dropped);
    match &outcome.patch {
        Some(path) => {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let dir = document.parent().filter(|d| !d.as_os_str().is_empty() && *d != Path::new("."));
            // contracts/cli.md "Changes to `review`" (specs/004-view-apply research R7).
            let (shown, apply) = match dir {
                Some(d) => {
                    let shown = d.join(&name).display().to_string();
                    (shown.clone(), format!("-C {} {shown}", d.display()))
                }
                None => (name.clone(), name.clone()),
            };
            let n = kept.len();
            let _ = writeln!(out, "wrote {name} ({n} change{})", if n == 1 { "" } else { "s" });
            let _ = writeln!(out, "  view:  copyholder view {shown}\n  apply: copyholder apply {apply}");
        }
        None => out.push_str("no changes to suggest\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::answer::tests::{answer_json, change_json};
    use super::consent::tests::Scripted;
    use super::provider::tests::{Fake, no_sleep, ok};
    use super::*;
    use crate::review::sources::tests::workspace;

    const DOC: &str = "+++\ntype = \"resume\"\n+++\n# Experience\n\n- Worked on payments.\n- Wrote docs.\n";
    const APP: &str = "qux/eng";

    fn setup(config: &str) -> (tempfile::TempDir, PathBuf) {
        let root = workspace(&[
            ("bank/bullets.markdown", "# Bullets\n\n- Built the payments ledger.\n\n## NEVER USE\n\n- Kubernetes\n"),
            ("bank/resume.markdown", ""),
            ("bank/work-history.markdown", "# Work History\n\nQux: ledger.\n"),
            ("qux/eng/resume.markdown", DOC),
            ("qux/eng/jd.markdown", "Wanted: ledgers, Kubernetes.\n"),
            (".copyholder/config.toml", config),
        ]);
        let doc = root.path().join(APP).join("resume.markdown");
        (root, doc)
    }

    const OLLAMA: &str = "[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\n";

    fn show() -> Result<provider::HttpResponse, String> {
        ok(&json!({ "model_info": { "q.context_length": 262_144 } }).to_string())
    }

    fn chat(answer: &str) -> Result<provider::HttpResponse, String> {
        ok(&json!({ "message": { "content": answer }, "done_reason": "stop", "prompt_eval_count": 500 }).to_string())
    }

    fn run(doc: &Path, t: &Fake, ask: &mut Scripted, store: &Path, var: &dyn Fn(&str) -> Option<String>) -> Result<Outcome, Error> {
        let mut progress = progress::tests::Recorded::default();
        let mut env = Env { transport: t, sleep: &no_sleep, var, ask, consent_store: store.into(), yes: false, user_dir: None, progress: &mut progress };
        review(doc, &mut env)
    }

    fn yes() -> Scripted {
        Scripted { terminal: true, answer: true, asked: 0 }
    }

    fn good_answer() -> String {
        answer_json(&[
            change_json("- Wrote docs.\n", "- Built the payments ledger.\n", "bank", "bullets.markdown", "Built the payments ledger."),
            change_json("- Worked on payments.\n", "- Ran Kubernetes for payments.\n", "job", "jd.markdown", "Kubernetes"),
        ])
    }

    #[test]
    fn writes_a_checked_patch_and_never_changes_the_document() {
        let (root, doc) = setup(OLLAMA);
        let t = Fake::new(vec![show(), chat(&good_answer())]);
        let store = root.path().join("data/consent.toml");
        let out = run(&doc, &t, &mut yes(), &store, &|_| None).unwrap();
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), DOC, "SC-002");
        let patch = out.patch.clone().unwrap();
        assert_eq!(patch, root.path().join(APP).canonicalize().unwrap().join("resume.review.patch"));
        let text = std::fs::read_to_string(&patch).unwrap();
        patch::check("resume.markdown", DOC, &DOC.replace("- Wrote docs.\n", "- Built the payments ledger.\n"), &text).unwrap();
        assert!(text.contains("+- Built the payments ledger."), "{text}");
        assert!(!text.contains("Kubernetes"), "SC-003");
        assert_eq!(out.kept().len(), 1);
        assert_eq!(out.warnings, ["bank/work-history.markdown has no NEVER USE section; it lists nothing to avoid"]);

        let r = report(&out, Path::new("qux/eng/resume.markdown"));
        assert_eq!(
            r,
            "observations:\n  o\nactions:\n  a\nchanges:\n  1. line 7: source bullets.markdown:3\ndropped:\n  - line 6: contains NEVER USE item \"Kubernetes\" (bank/bullets.markdown)\nwrote resume.review.patch (1 change)\n  view:  copyholder view qux/eng/resume.review.patch\n  apply: copyholder apply -C qux/eng qux/eng/resume.review.patch\n"
        );
        let req = t.body(1);
        assert!(req["messages"][1]["content"].as_str().unwrap().contains("=== qux/eng/resume.markdown (document) ==="));
    }

    #[test]
    fn progress_shows_the_wait_and_the_count() {
        let (root, doc) = setup(OLLAMA);
        let t = Fake::new(vec![show(), chat("nope"), chat(&good_answer())]);
        let mut ask = yes();
        let mut progress = progress::tests::Recorded::default();
        let mut env = Env {
            transport: &t,
            sleep: &no_sleep,
            var: &|_| None,
            ask: &mut ask,
            consent_store: root.path().join("consent.toml"),
            yes: false,
            user_dir: None,
            progress: &mut progress,
        };
        review(&doc, &mut env).unwrap();
        let wait = "start: sent 4 files (0.2 KB) to ollama qwen; waiting for the answer";
        assert_eq!(progress.0.len(), 6, "{:?}", progress.0);
        assert_eq!(progress.0[0], wait);
        assert_eq!(progress.0[1], "finish");
        assert!(progress.0[2].starts_with("step: the answer was unusable (not the expected JSON"), "{}", progress.0[2]);
        assert_eq!(progress.0[3..], [wait.to_string(), "finish".into(), "step: the model suggested 2 changes; checking them".into()]);
    }

    #[test]
    fn a_truncated_or_malformed_answer_is_asked_again_once() {
        let (root, doc) = setup(OLLAMA);
        let store = root.path().join("consent.toml");
        let cut = ok(&json!({ "message": { "content": "{" }, "done_reason": "length", "prompt_eval_count": 5 }).to_string());
        let t = Fake::new(vec![show(), cut, chat(&answer_json(&[]))]);
        let out = run(&doc, &t, &mut yes(), &store, &|_| None).unwrap();
        assert!(out.patch.is_none());
        let t = Fake::new(vec![show(), chat("nope"), chat("still nope")]);
        let e = run(&doc, &t, &mut yes(), &store, &|_| None).unwrap_err();
        assert!(matches!(e, Error::BadAnswer { .. }), "{e}");
        assert_eq!(t.count(), 3);
    }

    #[test]
    fn no_consent_means_no_request_and_no_file() {
        // SC-004: declined, or no terminal: zero requests, nothing written.
        let (root, doc) = setup(OLLAMA);
        let store = root.path().join("consent.toml");
        let before: Vec<_> = std::fs::read_dir(root.path().join(APP)).unwrap().flatten().map(|e| e.path()).collect();
        for mut ask in [Scripted { terminal: true, answer: false, asked: 0 }, Scripted { terminal: false, answer: true, asked: 0 }] {
            let t = Fake::new(vec![]);
            let e = run(&doc, &t, &mut ask, &store, &|_| None).unwrap_err();
            assert!(matches!(e, Error::NoConsent { .. }));
            assert_eq!(t.count(), 0);
        }
        let after: Vec<_> = std::fs::read_dir(root.path().join(APP)).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(before, after);
        assert!(!store.exists());
    }

    #[test]
    fn switching_provider_asks_again() {
        let (root, doc) = setup(OLLAMA);
        let store = root.path().join("consent.toml");
        let mut ask = yes();
        let t = Fake::new(vec![show(), chat(&answer_json(&[]))]);
        run(&doc, &t, &mut ask, &store, &|_| None).unwrap();
        let t = Fake::new(vec![show(), chat(&answer_json(&[]))]);
        run(&doc, &t, &mut ask, &store, &|_| None).unwrap();
        assert_eq!(ask.asked, 1);

        let config = "[review]\nprovider = \"anthropic\"\nmodel = \"claude-opus-5-5\"\napi_key_env = \"K\"\n";
        std::fs::write(root.path().join(".copyholder/config.toml"), config).unwrap();
        let reply = json!({ "content": [{ "type": "text", "text": answer_json(&[]) }], "stop_reason": "end_turn" });
        let t = Fake::new(vec![ok(&reply.to_string())]);
        let mut declined = Scripted { terminal: true, answer: false, asked: 0 };
        let e = run(&doc, &t, &mut declined, &store, &|_| Some("sk".into())).unwrap_err();
        assert!(matches!(e, Error::NoConsent { declined: true }));
        assert_eq!((declined.asked, t.count()), (1, 0));
        run(&doc, &t, &mut ask, &store, &|_| Some("sk".into())).unwrap();
        assert_eq!(ask.asked, 2);
        assert_eq!(t.count(), 1);
    }

    #[test]
    fn nothing_to_suggest_writes_no_file() {
        let (root, doc) = setup(OLLAMA);
        let store = root.path().join("consent.toml");
        let only_dropped = answer_json(&[change_json("- Wrote docs.\n", "- Wrote 9 docs.\n", "document", "", "Wrote docs.")]);
        for answer in [answer_json(&[]), only_dropped] {
            let t = Fake::new(vec![show(), chat(&answer)]);
            let out = run(&doc, &t, &mut yes(), &store, &|_| None).unwrap();
            assert!(out.patch.is_none());
            let r = report(&out, Path::new("resume.markdown"));
            assert!(r.starts_with("observations:\n  o\n"));
            assert!(r.ends_with("no changes to suggest\n"), "{r}");
        }
        let names: Vec<String> =
            std::fs::read_dir(root.path().join(APP)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
        assert!(!names.iter().any(|n| Path::new(n).extension().is_some_and(|e| e == "patch")));
    }

    #[test]
    fn failures_before_consent_send_nothing() {
        let (root, doc) = setup(OLLAMA);
        let store = root.path().join("consent.toml");
        let t = Fake::new(vec![]);
        let big = "[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\ncontext = 10\n";
        std::fs::write(root.path().join(".copyholder/config.toml"), big).unwrap();
        assert!(matches!(run(&doc, &t, &mut yes(), &store, &|_| None), Err(Error::TooLarge { limit: 10, .. })));
        let claude = "[review]\nprovider = \"anthropic\"\nmodel = \"m\"\napi_key_env = \"K\"\n";
        std::fs::write(root.path().join(".copyholder/config.toml"), claude).unwrap();
        assert!(matches!(run(&doc, &t, &mut yes(), &store, &|_| None), Err(Error::KeyMissing { .. })));
        std::fs::remove_file(root.path().join(".copyholder/config.toml")).unwrap();
        assert!(matches!(run(&doc, &t, &mut yes(), &store, &|_| None), Err(Error::NoConfig { .. })));
        let missing = root.path().join("nope.markdown");
        assert!(matches!(run(&missing, &t, &mut yes(), &store, &|_| None), Err(Error::Read { .. })));
        assert_eq!(t.count(), 0);
        assert!(!store.exists());
    }

    #[test]
    fn report_for_a_document_in_the_current_folder() {
        let c = Checked {
            change: checks::tests::change("a", "b", Some(sources::SourceKind::Bank), "bullets.markdown", "q"),
            verdict: Verdict::Kept { reworded_bank_item: true, cited: ("bank/bullets.markdown".into(), 2) },
            lines: Some((0, 1)),
        };
        let dropped = Checked { verdict: Verdict::Dropped { reason: "unsourced".into() }, lines: None, ..c.clone() };
        let out = Outcome {
            observations: vec![],
            actions: vec![],
            checked: vec![c.clone(), c, dropped],
            patch: Some("x/resume.review.patch".into()),
            warnings: vec![],
        };
        assert_eq!(
            report(&out, Path::new("resume.markdown")),
            "changes:\n  1. line 1: source bullets.markdown:2  [reworded bank item]\n  2. line 1: source bullets.markdown:2  [reworded bank item]\ndropped:\n  - change 3: unsourced\nwrote resume.review.patch (2 changes)\n  view:  copyholder view resume.review.patch\n  apply: copyholder apply resume.review.patch\n"
        );
    }
}
