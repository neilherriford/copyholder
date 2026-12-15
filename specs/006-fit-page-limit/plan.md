# Implementation Plan: Fit a Document to Its Page Limit

**Branch**: `006-fit-page-limit` | **Date**: 2026-12-14 | **Spec**: [spec.md](./spec.md)

## Summary

`copyholder fit` lays a document out exactly as `render` does and measures its problems. It asks
`review`'s model for find-and-replace cuts, then keeps only the cuts that a fresh layout proves
helpful, round by round. Kept cuts are written as a checked patch. Decisions are in
[research.md](./research.md).

## Technical Context

**Language/Version**: unchanged (Rust 1.96, edition 2024)

**Primary Dependencies**: none new. Reuses `layout`, `document`, `template` (Feature 1),
`review` (config, consent, provider, `ask_model`, NEVER USE, `locate`, patch check and write),
and `patch` (Feature 4) for viewing and applying.

**Storage**: a patch file next to the document; consent records as in Feature 3.

**Testing**: unit tests on real layouts of small generic documents with the built-in fonts.
Canned answers go through the fake `Transport`, plus one command-line run against the local fake
Ollama server. Tests check `git apply --check` (SC-002), re-render the patched copy (SC-003), and
compare with `render`'s overflow count (SC-005).

**Target Platform / Project Type**: unchanged (macOS and Linux command-line tool)

**Performance / Scale**: at most 3 requests. Each kept-or-dropped decision is one layout of the
document, a few milliseconds each.

## Constitution Check

| Principle | How this plan complies | Pre | Post |
|-----------|------------------------|-----|------|
| I. Safe Rust 2024 | No `unsafe`; no new crates. | ✅ | ✅ |
| II. Actionable Errors | `StillOver` and the new template errors have `help()`. Drops are reported with reasons. | ✅ | ✅ |
| III. Unit tests | Measuring, patterns, checks and rounds are tested in-module on real layouts. | ✅ | ✅ |
| IV. Strict Clippy | No change to lints. | ✅ | ✅ |
| V. Short docs | These documents list only what differs from Features 1, 3 and 4. | ✅ | ✅ |

There are no violations, so Complexity Tracking is omitted.

## Project Structure

```text
specs/006-fit-page-limit/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/cli.md

assets/prompts/fit.md           # built-in instructions (overridable as prompts/fit.md)
src/
├── main.rs                     # + `fit <DOCUMENT> [--yes]`
├── error.rs                    # + StillOver
├── document/markdown.rs        # + Block.item_lines
├── layout/paginate.rs          # + PlacedLine.origin
├── template/schema.rs          # + [[keep_on_page]]
├── fit/
│   ├── mod.rs                  # fit(): orchestration, Outcome, report()
│   ├── measure.rs              # Measure and Problem from a Layout (R2, R3)
│   ├── patterns.rs             # Shortening patterns from the bank (R4)
│   ├── answer.rs               # schema and parse (find, replace, reason)
│   ├── checks.rs               # static checks (R6)
│   └── rounds.rs               # lay out, keep or drop, groups (R5)
└── review/checks.rs            # locate() made pub(crate)
tests/cli.rs                    # + fit against fake Ollama, then apply and render
```

**Structure Decision**: a `fit` module beside `review` and `bank`. Measuring lives in `fit`, but
it reads the layout through two small additions to `document` and `layout`, so `render` still
owns layout.
