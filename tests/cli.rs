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
