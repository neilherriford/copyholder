# Implementation Plan: Set Up a Workspace and Start an Application

**Branch**: `002-workspace-start` | **Date**: 2026-12-12 | **Spec**: [spec.md](./spec.md)

## Summary

Two new subcommands are added to the existing crate. Each runs four steps: find the workspace,
plan the paths, create each one only if it is missing, then print a report. Only new decisions
are recorded in [research.md](./research.md); everything else follows the
[Feature 1 plan](../001-render-markdown-pdf/plan.md).

## Technical Context

**Language/Version**: unchanged (Rust 1.96, edition 2024)

**Primary Dependencies**: adds `deunicode`. `tempfile` moves from rendering-only use to shared use.

**Storage**: files in the workspace only

**Testing**: unit tests against temporary folders. `tests/cli.rs` gains exit-code and stdout
checks for `init` and `start`.

**Target Platform / Project Type**: unchanged (macOS and Linux command-line tool)

**Performance / Scale**: at most a dozen files per run; nothing to tune.

## Constitution Check

| Principle | How this plan complies | Pre | Post |
|-----------|------------------------|-----|------|
| I. Safe Rust 2024 | `deunicode` is pure safe Rust. | ✅ | ✅ |
| II. Actionable Errors | New `Error` variants each have `help()`, and `main` prints them. | ✅ | ✅ |
| III. Unit tests | Slug, discovery, create-only writes and both commands are tested in-module. | ✅ | ✅ |
| IV. Strict Clippy | No change to lints. | ✅ | ✅ |
| V. Short docs | These documents cover only new decisions and link to Feature 1 for the rest. | ✅ | ✅ |

There are no violations, so Complexity Tracking is omitted.

## Project Structure

```text
specs/002-workspace-start/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/cli.md

src/
├── main.rs            # + `init` and `start` subcommands; prints a Report
├── error.rs           # + EmptyName, ReservedName, MissingBank, Create
└── workspace/
    ├── mod.rs         # Workspace::discover, in_git
    ├── slug.rs        # FR-005
    ├── create.rs      # Report, create_dir / create_file (no clobber)
    ├── init.rs        # BANK list, init()
    └── start.rs       # start()
tests/cli.rs           # + init/start cases
```

**Structure Decision**: new code lives in its own `workspace` module beside `render`, in the same
library and binary.
