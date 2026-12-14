# Implementation Plan: Backport a Tailored Document into the Bank

**Branch**: `005-bank-backport` | **Date**: 2026-12-14 | **Spec**: [spec.md](./spec.md)

## Summary

`copyholder bank` finds the document lines the bank lacks. It sends only those lines, with the
bank, to `review`'s model, then checks each suggested change in code. The kept changes are
written as a multi-file patch against `bank/`, which Feature 4 views and applies. Decisions are
in [research.md](./research.md).

## Technical Context

**Language/Version**: unchanged (Rust 1.96, edition 2024)

**Primary Dependencies**: none new. Reuses `review` (config, consent, provider, sources, checks
helpers) and `patch` (`diff::ratio`, `apply`, `notes`).

**Storage**: a patch file next to the document; consent records as in Feature 3.

**Testing**: unit tests with canned answers through the fake `Transport`, plus one command-line
run against the local fake Ollama server in `tests/cli.rs`. Patches are also checked with
`git apply --check` in tests (SC-002).

**Target Platform / Project Type**: unchanged (macOS and Linux command-line tool)

**Performance / Scale**: at most one request (plus retries). No request when there are no
candidates.

## Constitution Check

| Principle | How this plan complies | Pre | Post |
|-----------|------------------------|-----|------|
| I. Safe Rust 2024 | No `unsafe`; nothing new outside the standard library and existing crates. | ✅ | ✅ |
| II. Actionable Errors | `review`'s errors are reused, each with `help()`. Drops are reported with reasons. | ✅ | ✅ |
| III. Unit tests | Candidates, checks, edits and the patch are tested in-module. The flow is tested through the fake transport. | ✅ | ✅ |
| IV. Strict Clippy | No change to lints. | ✅ | ✅ |
| V. Short docs | These documents cover only what differs from Features 3 and 4 and link to them. | ✅ | ✅ |

There are no violations, so Complexity Tracking is omitted.

## Project Structure

```text
specs/005-bank-backport/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/  cli.md  model-answer.md

assets/prompts/bank.md          # built-in prompt (overridable as prompts/bank.md)
src/
├── main.rs                     # + `bank <DOCUMENT> [--yes]`
├── bank/
│   ├── mod.rs                  # bank(): orchestration, Outcome, report()
│   ├── candidates.rs           # normalising, candidate lines (R2)
│   ├── answer.rs               # schema, parse (contracts/model-answer.md)
│   ├── checks.rs               # verdicts (R5)
│   └── edit.rs                 # in-memory bank edits, multi-file diff, check (R6)
├── review/
│   ├── mod.rs                  # ask_model generic over schema and parser
│   ├── consent.rs              # preview takes the command and the items sent
│   ├── checks.rs               # tokens/fact helpers made pub(crate)
│   ├── prompt.rs               # instructions() takes the prompt name
│   └── patch.rs                # write() takes the suffix
└── patch/notes.rs              # `bank of` header; file-aware notes (R7)
tests/cli.rs                    # + sample, edit, bank against fake Ollama, then apply
```

**Structure Decision**: a `bank` module beside `review`. The shared pieces stay in `review` and
are generalised in place. Nothing is moved, so Feature 3's tests keep covering them.
