//! CLI wiring only: exit codes and stdout/stderr (contracts/cli.md).
//! Behavior is covered by unit tests.

use assert_cmd::Command;

fn cmd(cache: &std::path::Path) -> Command {
    let mut c = Command::cargo_bin("copyholder").unwrap();
    c.env("COPYHOLDER_CACHE_DIR", cache);
    c
}

#[test]
fn render_then_up_to_date() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("notes.md");
    std::fs::write(&doc, "# Foo\n\nThe cat sat.\n").unwrap();
    let cache = dir.path().join("cache");
    let out = cmd(&cache).arg("render").arg(&doc).output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "wrote notes.pdf (1 page)\n");
    let out = cmd(&cache).arg("render").arg(&doc).output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "notes.pdf is up to date\n");
}

#[test]
fn warnings_go_to_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("notes.md");
    std::fs::write(&doc, "The cat sat on teh mat.\n").unwrap();
    let out = cmd(&dir.path().join("cache")).arg("render").arg(&doc).output().unwrap();
    assert!(out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("warning: notes.md:1: unknown word \"teh\"\n  help: "), "{err}");
}

#[test]
fn errors_exit_1_with_help() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("notes.md");
    std::fs::write(&doc, "> quoted\n").unwrap();
    let out = cmd(&dir.path().join("cache")).arg("render").arg(&doc).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with("error: ") && err.contains(":1: unsupported markdown: block quote") && err.contains("\n  help: "), "{err}");
    assert!(!dir.path().join("notes.pdf").exists());
}

#[test]
fn bad_usage_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let out = cmd(dir.path()).arg("rendr").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = cmd(dir.path()).arg("render").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

fn run(dir: &std::path::Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::cargo_bin("copyholder").unwrap().current_dir(dir).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn init_then_start_then_start_again() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _, err) = run(dir.path(), &["start", "Acme", "Engineer"]);
    assert_eq!(code, 1);
    assert!(err.contains("error: there is no bank resume") && err.contains("copyholder init"), "{err}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing created");

    let (code, out, _) = run(dir.path(), &["init"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("created:\n  bank/\n  bank/resume.markdown\n"), "{out}");
    let in_git = dir.path().ancestors().any(|d| d.join(".git").exists());
    assert_eq!(out.contains("\n  git init\n"), !in_git, "{out}");
    assert!(out.contains("  .copyholder/config.toml\n"), "{out}");
    let config = std::fs::read_to_string(dir.path().join(".copyholder/config.toml")).unwrap();
    assert!(config.lines().all(|l| l.starts_with('#')), "no terminal: a commented template\n{config}");
    assert!(out.contains("choose a model in .copyholder/config.toml"), "{out}");

    let (code, out, _) = run(dir.path(), &["start", "Acme, Inc.", "Staff Engineer"]);
    assert_eq!(code, 0);
    assert!(out.contains("  acme-inc/staff-engineer/resume.markdown\n"), "{out}");
    assert!(out.contains("next:\n  paste the job description into acme-inc/staff-engineer/jd.markdown"), "{out}");
    assert!(!out.contains("git init"), "only init suggests git init: {out}");

    let (code, out, _) = run(&dir.path().join("acme-inc"), &["start", "acme inc", "staff engineer"]);
    assert_eq!(code, 0, "runs from a subfolder");
    assert!(!out.contains("created:"), "{out}");
    assert!(out.contains("skipped (already existed):\n  acme-inc/\n"), "{out}");
}

#[test]
fn git_hint_disappears_inside_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    let (code, out, _) = run(dir.path(), &["init"]);
    assert_eq!(code, 0);
    assert!(!out.contains("git init"), "{out}");
}

#[test]
fn bad_names_and_usage() {
    let dir = tempfile::tempdir().unwrap();
    run(dir.path(), &["init"]);
    let (code, _, err) = run(dir.path(), &["start", "!!!", "Engineer"]);
    assert_eq!(code, 1);
    assert!(err.contains("company `!!!` has no letters or digits") && err.contains("help:"), "{err}");
    let (code, _, err) = run(dir.path(), &["start", "Bank", "Engineer"]);
    assert_eq!(code, 1, "{err}");
    let (code, _, _) = run(dir.path(), &["start", "Acme"]);
    assert_eq!(code, 2, "missing position is a usage error");
}

/// A fake Ollama on localhost: answers `/api/show` and `/api/chat` like the real one.
/// This is an integration test because the `main.rs` wiring and real HTTP can't be covered by
/// unit tests; nothing leaves the machine.
fn fake_ollama(answer: String) -> (u16, std::thread::JoinHandle<usize>) {
    fake_ollama_answers(vec![answer])
}

/// A fake Ollama server: one `/api/show`, then one `/api/chat` per answer, in order.
fn fake_ollama_answers(answers: Vec<String>) -> (u16, std::thread::JoinHandle<usize>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let mut served = 0;
        let mut answers = answers.into_iter();
        for stream in listener.incoming().take(1 + answers.len()) {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let reply = if request_line.contains("/api/show") {
                r#"{"model_info":{"qwen3.context_length":262144}}"#.to_string()
            } else {
                let msg = serde_json::json!({ "content": answers.next().unwrap_or_default() });
                format!(r#"{{"message":{msg},"done_reason":"stop","prompt_eval_count":3000}}"#)
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
            served += 1;
        }
        served
    });
    (port, handle)
}

#[test]
fn sample_then_review_writes_a_patch_that_applies() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    let (code, out, err) = run(dir.path(), &["sample", "ws"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("EXPECTED.markdown"), "{out}");

    let bullet = "Designed an idempotent payments API that handled 2,000 requests per second without double charges.";
    let answer = serde_json::json!({
        "observations": ["The job stresses idempotent APIs."],
        "actions": [],
        "changes": [{
            "find": "- Worked on payments.\n",
            "replace": format!("- {bullet}\n"),
            "reason": "matches the job",
            "source": { "kind": "bank", "file": "bullets.markdown", "quote": bullet }
        }]
    })
    .to_string();
    let (port, server) = fake_ollama(answer);
    std::fs::create_dir(ws.join(".copyholder")).unwrap();
    std::fs::write(
        ws.join(".copyholder/config.toml"),
        format!("[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\nurl = \"http://127.0.0.1:{port}\"\n"),
    )
    .unwrap();
    let app = ws.join("corge-systems/senior-backend-engineer");
    let before = std::fs::read(app.join("resume.markdown")).unwrap();
    let review = |data: &str, yes: bool| {
        let mut c = Command::cargo_bin("copyholder").unwrap();
        c.current_dir(&ws).env("COPYHOLDER_DATA_DIR", dir.path().join(data));
        c.args(["review", "corge-systems/senior-backend-engineer/resume.markdown"]);
        if yes {
            c.arg("--yes");
        }
        c.output().unwrap()
    };

    let out = review("data-a", false);
    assert_eq!(out.status.code(), Some(1), "no terminal and no --yes");
    assert!(String::from_utf8_lossy(&out.stderr).contains("--yes"));

    let out = review("data-b", true);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let p = "corge-systems/senior-backend-engineer/resume.review.patch";
    assert!(stdout.ends_with(&format!(
        "wrote resume.review.patch (1 change)\n  view:  copyholder view {p}\n  apply: copyholder apply -C corge-systems/senior-backend-engineer {p}\n"
    )), "{stdout}");
    assert_eq!(server.join().unwrap(), 2, "one /api/show and one /api/chat");
    assert_eq!(std::fs::read(app.join("resume.markdown")).unwrap(), before, "the document is unchanged");

    // The printed commands work as printed, from the same folder (US3).
    let printed = |prefix: &str| -> Vec<String> {
        let line = stdout.lines().find_map(|l| l.trim().strip_prefix(prefix)).unwrap();
        line.split_whitespace().skip(1).map(String::from).collect()
    };
    let shown = Command::cargo_bin("copyholder").unwrap().current_dir(&ws).args(printed("view:")).arg("--display-only").output().unwrap();
    assert!(shown.status.success());
    assert!(String::from_utf8_lossy(&shown.stdout).starts_with("copyholder review of resume.markdown"));
    let applied = Command::cargo_bin("copyholder").unwrap().current_dir(&ws).args(printed("apply:")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&applied.stdout), "patched resume.markdown\n", "{}", String::from_utf8_lossy(&applied.stderr));
    assert!(std::fs::read_to_string(app.join("resume.markdown")).unwrap().contains(bullet));
}

fn view(args: &[&str]) -> (i32, String, String) {
    let out = Command::cargo_bin("copyholder").unwrap().arg("view").args(args).env_remove("CLICOLOR_FORCE").output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into())
}

#[test]
fn view_matches_bodge_on_the_parity_fixture() {
    for (args, expected) in [
        (vec![], "parity.expected"),
        (vec!["--context", "5"], "parity-context5.expected"),
        (vec!["--show-whitespace"], "parity-whitespace.expected"),
    ] {
        let mut all = vec!["--plain", "--display-only"];
        all.extend(args);
        all.push("tests/fixtures/parity.patch");
        let (code, out, err) = view(&all);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, std::fs::read_to_string(format!("tests/fixtures/{expected}")).unwrap(), "{expected}");
    }
}

#[test]
fn view_piped_has_no_color_and_reads_stdin() {
    let patch = std::fs::read_to_string("tests/fixtures/parity.patch").unwrap();
    let out = Command::cargo_bin("copyholder").unwrap().args(["view", "--display-only", "-"])
        .env_remove("CLICOLOR_FORCE").write_stdin(patch).output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), std::fs::read_to_string("tests/fixtures/parity.expected").unwrap());
}

#[test]
fn view_errors_and_usage() {
    let (code, _, err) = view(&["--display-only", "no/such.patch"]);
    assert_eq!(code, 1);
    assert!(err.starts_with("error: can't read no/such.patch: ") && err.contains("help: check the path"), "{err}");
    assert_eq!(view(&["--context", "4", "x.patch"]).0, 2);
}

/// SC-003: unchanged words on a paired line start in the same column on both lines.
#[test]
fn view_lines_up_unchanged_words() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("old.md"), dir.path().join("new.md"));
    std::fs::write(&old, "Foo Bar led the Qux Corp payments team for three years and cut pages in half.\n").unwrap();
    std::fs::write(&new, "Foo Bar led the Corge Systems payments team for four years and halved pages.\n").unwrap();
    let (code, out, _) = view(&["--plain", "--display-only", old.to_str().unwrap(), new.to_str().unwrap()]);
    assert_eq!(code, 0);
    let lines: Vec<&str> = out.lines().collect();
    let words = |l: &str| -> Vec<(usize, String)> {
        let chars: Vec<char> = l.chars().collect();
        let mut v = vec![];
        let mut i = 1;
        while i < chars.len() {
            if chars[i] == ' ' { i += 1; continue; }
            let start = i;
            while i < chars.len() && chars[i] != ' ' { i += 1; }
            v.push((start, chars[start..i].iter().collect()));
        }
        v
    };
    let (a, b) = (words(lines[0]), words(lines[1]));
    let (aw, bw): (Vec<&String>, Vec<&String>) = (a.iter().map(|w| &w.1).collect(), b.iter().map(|w| &w.1).collect());
    let mut checked = 0;
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, &aw, &bw) {
        if let similar::DiffOp::Equal { old_index, new_index, len } = op {
            for k in 0..len {
                assert_eq!(a[old_index + k].0, b[new_index + k].0, "{} in\n{out}", a[old_index + k].1);
                checked += 1;
            }
        }
    }
    assert!(checked >= 8, "{out}");
}

fn apply_in(dir: &std::path::Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::cargo_bin("copyholder").unwrap().current_dir(dir).arg("apply").args(args).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into())
}

#[test]
fn apply_then_again_then_reverse() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("f.md"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(dir.path().join("p.patch"), "--- a/f.md\n+++ b/f.md\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n").unwrap();
    assert_eq!(apply_in(dir.path(), &["--check", "p.patch"]).1, "would patch f.md\n");
    assert_eq!(apply_in(dir.path(), &["p.patch"]), (0, "patched f.md\n".into(), String::new()));
    let (code, _, err) = apply_in(dir.path(), &["p.patch"]);
    assert_eq!(code, 1);
    assert!(err.contains("error: f.md: change at line 1 doesn't match the file\n  help: it looks already applied; undo with -R"), "{err}");
    assert_eq!(apply_in(dir.path(), &["-R", "p.patch"]).0, 0);
    assert_eq!(std::fs::read_to_string(dir.path().join("f.md")).unwrap(), "one\ntwo\nthree\n");
}

#[test]
fn apply_usage_and_interactive_errors() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(apply_in(dir.path(), &["-p", "x", "p.patch"]).0, 2);
    let (code, _, err) = apply_in(dir.path(), &["-i", "-"]);
    assert_eq!(code, 1);
    assert!(err.contains("-i can't read the patch from stdin"), "{err}");
    std::fs::write(dir.path().join("p.patch"), "--- a/f.md\n+++ b/f.md\n@@ -1 +1 @@\n-a\n+b\n").unwrap();
    let (code, _, err) = apply_in(dir.path(), &["-i", "p.patch"]);
    assert_eq!(code, 1);
    assert!(err.contains("-i needs a terminal"), "{err}");
}

#[test]
fn sample_then_bank_writes_a_patch_that_applies() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    assert_eq!(run(dir.path(), &["sample", "ws"]).0, 0);
    let app = ws.join("corge-systems/senior-backend-engineer");
    let resume = app.join("resume.markdown");
    let new_line = "- Cut settlement delays at Qux Corp from hours to minutes.";
    let text = std::fs::read_to_string(&resume).unwrap().replace("- Worked on payments.\n", &format!("- Worked on payments.\n{new_line}\n"));
    std::fs::write(&resume, &text).unwrap();
    let line = text.lines().position(|l| l == new_line).unwrap() + 1;
    let answer = serde_json::json!({
        "observations": ["One new bullet."],
        "changes": [{
            "file": "bullets", "heading": "", "kind": "new", "replaces": "",
            "line": new_line, "candidate": line, "quote": new_line, "reason": "reusable"
        }]
    })
    .to_string();
    let (port, server) = fake_ollama(answer);
    std::fs::create_dir(ws.join(".copyholder")).unwrap();
    std::fs::write(ws.join(".copyholder/config.toml"), format!("[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\nurl = \"http://127.0.0.1:{port}\"\n")).unwrap();
    let bank_before = std::fs::read(ws.join("bank/bullets.markdown")).unwrap();

    let out = Command::cargo_bin("copyholder").unwrap().current_dir(&ws).env("COPYHOLDER_DATA_DIR", dir.path().join("data"))
        .args(["bank", "corge-systems/senior-backend-engineer/resume.markdown", "--yes"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let p = "corge-systems/senior-backend-engineer/resume.bank.patch";
    assert!(stdout.ends_with(&format!("wrote resume.bank.patch (1 change)\n  view:  copyholder view {p}\n  apply: copyholder apply -C . {p}\n")), "{stdout}");
    assert_eq!(server.join().unwrap(), 2, "one /api/show and one /api/chat");
    assert_eq!(std::fs::read(ws.join("bank/bullets.markdown")).unwrap(), bank_before, "the bank is unchanged");

    // SC-002, where git is installed.
    if let Ok(check) = std::process::Command::new("git").args(["apply", "--check", p]).current_dir(&ws).env("GIT_CEILING_DIRECTORIES", dir.path()).output() {
        assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    }
    let apply = stdout.lines().find_map(|l| l.trim().strip_prefix("apply:")).unwrap();
    let applied = Command::cargo_bin("copyholder").unwrap().current_dir(&ws).args(apply.split_whitespace().skip(1)).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&applied.stdout), "patched bank/bullets.markdown\n", "{}", String::from_utf8_lossy(&applied.stderr));
    assert!(std::fs::read_to_string(ws.join("bank/bullets.markdown")).unwrap().contains(new_line));
}

/// A resume of jobs whose paragraphs end in a short last line, just over its 2-page limit.
fn over_limit_resume() -> String {
    use copyholder::fit::measure;
    let front = "+++\ntype = \"resume\"\nname = \"Foo Bar\"\ntitle = \"Baz Engineer\"\ncity = \"CITY\"\nstate = \"ST\"\n\
        email = \"first.last@example.com\"\nphone = \"212-555-1212\"\nlinkedin = \"linkedin.com/in/foo-bar\"\ngithub = \"github.com/foobar\"\n+++\n";
    let fonts = copyholder::layout::faces::Fonts::load();
    let locations = copyholder::template::lookup::Locations::default();
    (30..80)
        .map(|n| {
            let body: String = (0..n).map(|i| if i % 4 == 0 { format!("## Qux{i} Corp\n\n") } else { String::new() } + &fit_para(i) + "\n\n").collect();
            format!("{front}# Experience\n\n{body}")
        })
        .find(|text| {
            let (doc, t, l) = measure::layout(std::path::Path::new("resume.markdown"), text, &locations, &fonts).unwrap();
            measure::measure(&l, &doc, t.settings.page_limit, &[]).over().is_some()
        })
        .unwrap()
}

fn fit_para(i: usize) -> String {
    format!("Qux{i} Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.")
}

#[test]
fn fit_writes_a_patch_that_renders_within_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    assert_eq!(run(dir.path(), &["sample", "ws"]).0, 0);
    let rel = "corge-systems/senior-backend-engineer/resume.markdown";
    let text = over_limit_resume();
    std::fs::write(ws.join(rel), &text).unwrap();
    let (code, _, err) = run(&ws, &["render", rel]);
    assert_ne!(code, 0);
    assert!(err.contains("over the page limit"), "{err}");

    let cuts: Vec<serde_json::Value> = (0..12)
        .map(|i| serde_json::json!({ "find": fit_para(i), "replace": fit_para(i).replacen("Lorem ipsum dolor sit amet, ", "", 1), "reason": "filler" }))
        .collect();
    let first = serde_json::json!({ "observations": ["Long openings."], "changes": cuts }).to_string();
    let empty = serde_json::json!({ "observations": [], "changes": [] }).to_string();
    let (port, _server) = fake_ollama_answers(vec![first, empty.clone(), empty]);
    std::fs::create_dir_all(ws.join(".copyholder")).unwrap();
    std::fs::write(ws.join(".copyholder/config.toml"), format!("[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\nurl = \"http://127.0.0.1:{port}\"\n")).unwrap();

    let out = Command::cargo_bin("copyholder").unwrap().current_dir(&ws).env("COPYHOLDER_DATA_DIR", dir.path().join("data")).args(["fit", rel, "--yes"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.starts_with("before: ") && stdout.contains("\nafter: fits in 2 pages"), "{stdout}");
    assert_eq!(std::fs::read_to_string(ws.join(rel)).unwrap(), text, "SC-001");
    let p = "corge-systems/senior-backend-engineer/resume.fit.patch";
    if let Ok(check) = std::process::Command::new("git").args(["apply", "--check", "-p1", "--directory=corge-systems/senior-backend-engineer", p]).current_dir(&ws).env("GIT_CEILING_DIRECTORIES", dir.path()).output() {
        assert!(check.status.success(), "SC-002: {}", String::from_utf8_lossy(&check.stderr));
    }
    let apply = stdout.lines().find_map(|l| l.trim().strip_prefix("apply:")).unwrap();
    let applied = Command::cargo_bin("copyholder").unwrap().current_dir(&ws).args(apply.split_whitespace().skip(1)).output().unwrap();
    assert!(applied.status.success(), "{}", String::from_utf8_lossy(&applied.stderr));
    let (code, _, err) = run(&ws, &["render", rel]);
    assert_eq!(code, 0, "SC-003: {err}");
}

#[test]
fn fit_that_cant_fit_exits_one_after_the_report() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    assert_eq!(run(dir.path(), &["sample", "ws"]).0, 0);
    let rel = "corge-systems/senior-backend-engineer/resume.markdown";
    std::fs::write(ws.join(rel), over_limit_resume()).unwrap();
    let bad = serde_json::json!({ "observations": [], "changes": [{ "find": fit_para(0), "replace": fit_para(0).replace("Lorem", "Kubernetes"), "reason": "r" }] }).to_string();
    let empty = serde_json::json!({ "observations": [], "changes": [] }).to_string();
    let (port, _server) = fake_ollama_answers(vec![bad, empty]);
    std::fs::create_dir_all(ws.join(".copyholder")).unwrap();
    std::fs::write(ws.join(".copyholder/config.toml"), format!("[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\nurl = \"http://127.0.0.1:{port}\"\n")).unwrap();
    let out = Command::cargo_bin("copyholder").unwrap().current_dir(&ws).env("COPYHOLDER_DATA_DIR", dir.path().join("data")).args(["fit", rel, "--yes"]).output().unwrap();
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout.ends_with("no cuts helped\n"), "{stdout}");
    assert!(stderr.contains("is still over the page limit by") && stderr.contains("help: cut by hand"), "{stderr}");
}
