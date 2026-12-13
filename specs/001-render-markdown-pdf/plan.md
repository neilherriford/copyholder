# Implementation Plan: Render Markdown to PDF

**Branch**: `001-render-markdown-pdf` | **Date**: 2026-12-11 | **Spec**: [spec.md](./spec.md)

## Summary

A single Rust crate builds the `copyholder` binary. The render pipeline runs in this order:
parse → resolve template → spell-check → lay out → check the page limit → write the PDF
atomically. Parsing uses `pulldown-cmark`, the PDF is produced with `krilla`, and justified line
layout is our own code. Decisions are in [research.md](./research.md).

## Technical Context

**Language/Version**: Rust 1.96, edition 2024

**Primary Dependencies**: `clap`, `pulldown-cmark`, `toml` + `serde`, `krilla` (no default
features), `rustybuzz` (shaping), `rustybuzz`'s `ttf-parser` (font metrics), `spellbook`, `directories`, `tempfile`,
`hypher`, `blake3`, `thiserror`. On macOS only: `objc2-app-kit` and `objc2-foundation` (system spell
checker)

**Storage**: Files only. Render records are kept in the user cache directory.

**Testing**: `cargo test` with in-module unit tests. A few CLI tests use `assert_cmd`. PDF checks use
`pdf-extract` and `lopdf` (dev-dependencies). Coverage is measured with `cargo llvm-cov`.

**Target Platform**: macOS and Linux CLI

**Project Type**: CLI (library and binary in one crate)

**Performance Goals / Constraints / Scale**: SC-005. One document per run.

## Constitution Check

| Principle | How this plan complies | Pre | Post |
|-----------|------------------------|-----|------|
| I. Safe Rust 2024 | `edition = "2024"` and `unsafe_code = "forbid"`. All dependencies are safe at our call sites. | ✅ | ✅ |
| II. Actionable Errors | Every `thiserror` error variant carries a `help` line. Only `main` prints, to stderr. | ✅ | ✅ |
| III. Unit tests | Each module has `#[cfg(test)]`. `tests/cli.rs` covers only exit codes and stderr wiring. | ✅ | ✅ |
| IV. Strict Clippy | `Cargo.toml` contains the exact `[lints.clippy]` block. No uncommented `allow`. | ✅ | ✅ |
| V. Short docs | Each artifact links to the others rather than repeating them. | ✅ | ✅ |

There are no violations, so Complexity Tracking is omitted.

## Project Structure

```text
specs/001-render-markdown-pdf/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/  cli.md  files.md

Cargo.toml
assets/
├── fonts/          # Latin Modern Roman + TeX Gyre Heros OTFs (GUST Font License); see research
├── dict/           # en_US.aff, en_US.dic
└── templates/      # resume, farmer-resume, cover-letter, farmer-cover, notes (.toml)
src/
├── main.rs         # clap entry; prints errors/warnings; exit codes
├── lib.rs
├── error.rs        # Error enum + help text
├── render.rs       # pipeline orchestration
├── document/       # frontmatter.rs, markdown.rs (→ Block list with line numbers), doctype.rs
├── template/       # schema.rs, slots.rs (`{field}`/`{page}` parsing), lookup.rs (FR-005a)
├── spell/          # mod.rs (trait + user-dictionary filter), hunspell.rs, macos.rs (cfg macos)
├── layout/         # shape.rs (rustybuzz), linebreak.rs (Knuth–Plass + hyphenate),
│                   # justify.rs, faces.rs (style → face, optical size), header.rs (rows/slots),
│                   # paginate.rs (keep-together, page specs, overflow),
│                   # fidelity.rs (test-only, SC-006)
├── pdf.rs          # krilla writer: glyphs, links, metadata
└── cache.rs        # render record (FR-010)
samples/            # resume.md, resume-farmer.md, cover-letter.md, cover-letter-farmer.md, notes.md
tests/cli.rs
```

**Samples**: `samples/` contains one valid document per built-in style. All content is generic:
- Body copy is lorem ipsum.
- Names, titles, employers and projects use metasyntactic names (`Foo Bar`, `Baz Engineer, Qux
  Corp`, project `quux`).
- Years count up from the Unix epoch (1970–1972, …).
- Contact details are fake: `first.last@example.com`, `212-555-1212`,
  `linkedin.com/in/foo-bar`, `github.com/foobar`, `CITY, ST`.

Each farmer sample keeps its specimen's structure: the same sections, entry counts, bullet counts
and roughly the same paragraph lengths, so it fills the same number of pages. Tests use the
samples as fixtures, and failure cases are built from them by small in-test edits (adding a line,
a code block, or a three-column table), so no broken copies are kept. The quickstart runs against
them.

**Structure Decision**: Use one crate with a library and a binary. That keeps unit tests next to the
code without needing a workspace.
