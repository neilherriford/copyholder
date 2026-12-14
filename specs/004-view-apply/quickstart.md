# Quickstart: View and Apply Review Patches

**Automated:** `cargo test --all-targets`. It runs bodge's ported tests, plus a test that
compares `view --plain` with bodge's output on a fixture of our own. The fixture is generic
`Foo Bar` text, and its expected output was made once with bodge. bodge's
`commit-me-not_sample.patch` stays out of the repository.

**Manual**, in a scratch folder made with `copyholder sample .`. First run
`copyholder review corge-systems/senior-backend-engineer/resume.markdown` (Feature 3
[quickstart](../003-review-patch/quickstart.md)), then copy the document to `before.markdown`.

| Step | Command | Expect |
|------|---------|--------|
| 1 | the `view:` command `review` printed | the notes, then aligned old and new lines in color; `(copied to clipboard)` |
| 2 | the same with `--plain --display-only \| cat` | no color codes; nothing copied |
| 3 | the `apply:` command with `--check` | `would patch resume.markdown`; `cmp` with `before.markdown` shows no difference |
| 4 | the `apply:` command | `patched resume.markdown` |
| 5 | step 4 again | exit 1; the error says the patch looks already applied, try `-R`; the file is unchanged |
| 6 | step 4 with `-R` | `cmp` with `before.markdown` shows no difference (SC-001) |
| 7 | step 4 with `-i`; answer `y`, then `n` to the rest | only the first change block is in the document |
| 8 | `copyholder view before.markdown <dir>/resume.markdown` | the same blocks as step 1, without the notes |
| 9 | `~/development/bodge/target/release/bodge view --plain --display-only ~/development/bodge/commit-me-not_sample.patch` and `copyholder view --plain --display-only` on the same file | identical output (SC-004) |
