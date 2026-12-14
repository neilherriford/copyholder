# Implementation Plan: View and Apply Review Patches

**Branch**: `004-view-apply` | **Date**: 2026-12-13 | **Spec**: [spec.md](./spec.md)

## Summary

`view` and `apply` are ported from bodge into `src/patch/` and adapted to copyholder's errors and
lints. `view` adds the review notes. `apply -i` filters the patch to the accepted change blocks
before the normal apply. `review` checks its patch with the same apply and prints the new
commands. Decisions are in [research.md](./research.md).

## Technical Context

**Language/Version**: unchanged (Rust 1.96, edition 2024)

**Primary Dependencies**: adds `diffy` 0.5 and `colored` 3, both as in bodge.

**Storage**: none new. `apply` rewrites the files the patch names.

**Testing**: bodge's 119 unit tests ported in-module, plus new tests for notes, `-i` filtering,
the already-applied hint and the review hand-off. The clipboard and prompts are traits with
fakes. Command-line tests cover exit codes, plus a bodge-parity fixture (quickstart).

**Target Platform / Project Type**: unchanged (macOS and Linux command-line tool)

**Performance / Scale**: documents of a few hundred lines; line pairing is O(n·m) per change
block, as in bodge.

## Constitution Check

| Principle | How this plan complies | Pre | Post |
|-----------|------------------------|-----|------|
| I. Safe Rust 2024 | The ported code has no `unsafe`. The new crates are used through safe APIs. | ✅ | ✅ |
| II. Actionable Errors | bodge's `String` errors become `Error` variants with `help()` (contracts/cli.md). | ✅ | ✅ |
| III. Unit tests | The ported tests stay in-module; every error case in the contract has a test. | ✅ | ✅ |
| IV. Strict Clippy | bodge has no lint config, so the ported code is fixed to pass pedantic. Every `#[allow]` gets a comment. | ✅ | ✅ |
| V. Short docs | The options are defined by bodge's README. These documents list only the differences. | ✅ | ✅ |

There are no violations, so Complexity Tracking is omitted.

## Project Structure

```text
specs/004-view-apply/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/cli.md

src/
├── main.rs              # + `view`, `apply` subcommands; terminal Prompt, pbcopy Clipboard
├── error.rs             # + patch error variants; − GitMissing
├── patch/
│   ├── mod.rs           # view(), apply() entry points, Clipboard and Prompt traits
│   ├── align.rs         # from bodge
│   ├── diff.rs          # from bodge
│   ├── convert.rs       # bodge's patch.rs
│   ├── render.rs        # from bodge
│   ├── apply.rs         # from bodge, returning Error; + already-applied check
│   ├── notes.rs         # review notes: split off, number → line
│   └── select.rs        # -i: change blocks, reduced patch text
└── review/patch.rs      # git_check → patch::apply check; report prints view/apply
tests/cli.rs             # + view/apply exit codes, bodge-parity fixture
tests/fixtures/parity.{patch,expected}  # generic text; expected made with bodge
```

**Structure Decision**: `patch` sits beside `render`, `workspace` and `review`. `review` depends
on it, and it depends on nothing from `review`.
