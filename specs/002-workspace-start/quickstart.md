# Quickstart: Set Up a Workspace and Start an Application

Build with `cargo build`, then run the following in an empty scratch folder. Expected output is
described in [contracts/cli.md](./contracts/cli.md).

| Step | Command | Expect |
|------|---------|--------|
| 1 | `copyholder start Acme Engineer` | exit 1, help says run `copyholder init`, folder still empty |
| 2 | `copyholder init` | `bank/` with eight files, and `git init` among the next steps |
| 3 | `echo foo > bank/resume.markdown` | — |
| 4 | `copyholder start "Acme, Inc." "Staff Engineer"` | `acme-inc/staff-engineer/` with four files; `cmp bank/resume.markdown acme-inc/staff-engineer/resume.markdown` succeeds |
| 5 | `echo bar >> acme-inc/staff-engineer/jd.markdown`, then rerun step 4 | everything listed as skipped, and `jd.markdown` still ends in `bar` |
| 6 | `rm bank/profiles.markdown && copyholder init` | only `bank/profiles.markdown` created |
| 7 | `copyholder start "!!!" x` and `copyholder start Bank x` | exit 1 both times, nothing created |
| 8 | `copyholder start Acme Principal`; then `git init && rm bank/bullets.markdown && copyholder init` | no `git init` in either output |

Gates: `CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets --all-features` and
`cargo test --all-targets`.
