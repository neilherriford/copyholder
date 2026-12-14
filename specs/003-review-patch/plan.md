# Implementation Plan: Review a Document and Suggest Changes as a Patch

**Branch**: `003-review-patch` | **Date**: 2026-12-13 | **Spec**: [spec.md](./spec.md)

## Summary

`copyholder review` runs these steps in order: gather the sources, load the config, get consent,
build the prompt, call the provider, then check each change in code. It writes the surviving
changes as a checked unified diff. The model returns structured edits, never a diff. Decisions
are in [research.md](./research.md).

## Technical Context

**Language/Version**: unchanged (Rust 1.96, edition 2024)

**Primary Dependencies**: adds `ureq` 3 (default rustls TLS), `serde_json` and `similar`.
Feature 4 replaced the `git apply --check` step with copyholder's own apply, so `git` isn't needed.

**Storage**: a patch file next to the document; consent records in the user data folder.

**Testing**: unit tests with a fake `Transport` and canned answers. One command-line test runs
against a local `TcpListener` server that answers like Ollama. No test uses the network or a key.

**Target Platform / Project Type**: unchanged (macOS and Linux command-line tool)

**Performance / Scale**: one request per review (plus retries). The model's response time
dominates, and `timeout_secs` defaults to 600.

## Constitution Check

| Principle | How this plan complies | Pre | Post |
|-----------|------------------------|-----|------|
| I. Safe Rust 2024 | No `unsafe` in this crate. The TLS libraries are dependencies used through safe APIs. | ✅ | ✅ |
| II. Actionable Errors | Each case in contracts/cli.md is an `Error` variant with `help()`. The key never appears in any message. | ✅ | ✅ |
| III. Unit tests | Checks, patch building, config, consent and both providers are tested in-module through the fake transport. | ✅ | ✅ |
| IV. Strict Clippy | No change to lints. | ✅ | ✅ |
| V. Short docs | These documents cover new decisions only and link to Features 1 and 2. | ✅ | ✅ |

There are no violations, so Complexity Tracking is omitted.

## Project Structure

```text
specs/003-review-patch/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/  cli.md  model-answer.md

assets/prompts/review.md      # built-in prompt (overridable)
assets/sample/                # fake baseline workspace + EXPECTED.markdown
src/
├── main.rs                   # + `review <DOCUMENT> [--yes]`, `sample <DIR>`
├── workspace/sample.rs       # writes assets/sample/ with the create-only Report
├── error.rs                  # + review error variants
└── review/
    ├── mod.rs                # review(): orchestration, Outcome
    ├── config.rs             # ReviewConfig lookup, key from env
    ├── sources.rs            # Source gathering, NEVER USE extraction
    ├── prompt.rs             # prompt text
    ├── answer.rs             # JSON schema, parse Answer
    ├── checks.rs             # Verdict per change (contracts/model-answer.md)
    ├── patch.rs              # apply, diff, notes, check (Feature 4: own apply), next free name
    ├── consent.rs            # records, preview, ask
    └── provider/
        ├── mod.rs            # Provider trait, Transport trait, retries
        ├── anthropic.rs
        └── ollama.rs
tests/cli.rs                  # + review against a local fake Ollama server
```

**Structure Decision**: a `review` module beside `render` and `workspace`. It reuses
`workspace::Workspace` for discovery and `template::lookup` for the config and prompt lookup
chain.
