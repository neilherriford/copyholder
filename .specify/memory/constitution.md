<!--
Sync Impact Report
- Version change: (template) → 1.0.0
- Principles defined: I. Safe Rust 2024; II. Actionable Errors; III. Unit Tests, High Coverage;
  IV. Strict Clippy; V. Short, Non-Repeating Docs
- Added sections: Technology Constraints, Definition of Done, Governance
- Removed sections: none
- Deferred TODOs: none
-->
# Copyholder Constitution

## Core Principles

### I. Safe Rust 2024

All crates MUST use `edition = "2024"`. `unsafe` code is forbidden: every crate MUST set
`[lints.rust] unsafe_code = "forbid"`. Dependencies are chosen to avoid requiring `unsafe` in
this codebase.

### II. Actionable Errors

User-facing errors MUST be written to stderr and MUST state (1) what happened and (2) what the
user can do to correct or fix it. Raw panics, bare `Debug` output, and unexplained error codes
MUST NOT be the user-facing result of a recoverable failure. Library code returns typed errors;
only the binary entry point formats and prints them.

### III. Unit Tests, High Coverage

Unit tests (in-module `#[cfg(test)]`) are the default; integration tests are added only when
behavior cannot be verified at the unit level. Every public function and every error path MUST
have test coverage. New code MUST NOT lower overall coverage.

### IV. Strict Clippy

Every crate MUST configure Clippy in `Cargo.toml` exactly as follows:

```toml
[lints.clippy]
all = { level = "warn", priority = -2 }
pedantic = { level = "warn", priority = -1 }
correctness = { level = "deny", priority = -1 }
```

A lint MUST NOT be silenced with `#[allow(...)]` (or `#[expect(...)]`) unless an adjacent
comment explains why.

### V. Short, Non-Repeating Docs

Every spec and plan MUST be short. A document MUST NOT restate content from an earlier
document; reference it instead.

## Technology Constraints

- Language: Rust, edition 2024, stable toolchain.
- Output: normal output to stdout; errors and diagnostics to stderr (Principle II).

## Definition of Done

Work is not done until all of the following pass from the workspace root:

- `CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets --all-features`
- `cargo test --all-targets --all-features`

## Governance

This constitution supersedes other practices. Every spec, plan, and review MUST check
compliance with it. Amendments are made via `/speckit-constitution`, recorded with a version
bump: MAJOR for removing or redefining a principle, MINOR for adding or materially expanding
one, PATCH for wording fixes.

**Version**: 1.0.0 | **Ratified**: 2026-12-11 | **Last Amended**: 2026-12-11
