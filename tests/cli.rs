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
