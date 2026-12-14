# Quickstart: Backport a Tailored Document into the Bank

**Automated:** `cargo test --all-targets`. It uses canned model answers through the fake
`Transport`, plus a command-line run against the local fake Ollama server. No test uses the
network or a key. Each written patch is also checked with `git apply --check` (SC-002).

**Manual**, against a real model, in a scratch folder made with `copyholder sample .`. Use the
config from the Feature 3 [quickstart](../003-review-patch/quickstart.md). Let
`A=corge-systems/senior-backend-engineer`. Before step 1, copy `bank/` to `bank-before/`.

| Step | Command | Expect |
|------|---------|--------|
| 1 | `cp bank/resume.markdown $A/copy.markdown && copyholder bank $A/copy.markdown` | `nothing to bank`; no consent question; no request sent (SC-004) |
| 2 | Edit `$A/resume.markdown`: reword the mentoring bullet, add a new profile line, add a bullet with `Kubernetes` and one with `Kafka`. Then run `copyholder bank $A/resume.markdown` | the preview lists only the candidates; the rewrite and the profile are kept; `Kubernetes` and `Kafka` are dropped with reasons |
| 3 | the printed `view:` command | notes, then the bank diffs |
| 4 | the printed `apply:` command with `--check`, then without | `would patch` / `patched bank/…`; the mentoring bullet appears once, reworded (SC-005) |
| 5 | `diff -r bank-before bank` before step 4, and `cmp` on the document | no changes until step 4 (SC-001) |
| 6 | run step 2's command again, before step 4 | `resume.bank-2.patch`; the first patch is unchanged |
