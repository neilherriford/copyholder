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
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let mut served = 0;
        for stream in listener.incoming().take(2) {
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
                let msg = serde_json::json!({ "content": answer });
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
    assert!(stdout.ends_with(
        "wrote resume.review.patch (1 change); apply with: git -C corge-systems/senior-backend-engineer apply resume.review.patch\n"
    ), "{stdout}");
    assert_eq!(server.join().unwrap(), 2, "one /api/show and one /api/chat");
    assert_eq!(std::fs::read(app.join("resume.markdown")).unwrap(), before, "the document is unchanged");
    let check = std::process::Command::new("git")
        .args(["apply", "--check", "resume.review.patch"])
        .current_dir(&app)
        .env("GIT_CEILING_DIRECTORIES", dir.path())
        .output()
        .unwrap();
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
}
