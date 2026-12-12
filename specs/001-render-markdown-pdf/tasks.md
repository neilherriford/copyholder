# Tasks: Render Markdown to PDF

**Input**: `specs/001-render-markdown-pdf/` — plan.md, spec.md, research.md, data-model.md,
contracts/, quickstart.md

**Tests**: Constitution Principle III applies to every task. Each task includes in-module
`#[cfg(test)]` unit tests covering its public functions and error paths. Separate test tasks
exist only for checks that span modules.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: the user story the task serves (US1–US6)

---

## Phase 1: Setup

- [ ] T001 Create `Cargo.toml` with these settings:
  - one crate `copyholder` (lib + bin), `edition = "2024"`;
  - `[lints.rust] unsafe_code = "forbid"`, and the exact `[lints.clippy]` block from the
    constitution;
  - the dependencies from plan.md Technical Context: `krilla` with `default-features = false`,
    and the `objc2-*` crates only under `[target.'cfg(target_os = "macos")'.dependencies]`;
  - dev-dependencies `assert_cmd`, `lopdf`, `pdf-extract`, `tempfile`.

  Also create stub `src/main.rs` and `src/lib.rs`.
- [ ] T002 [P] Add the font OTFs listed in research.md (Fonts) to `assets/fonts/`, with their GUST
  Font License texts in `assets/fonts/LICENSE-*`
- [ ] T003 [P] Add the en_US Hunspell dictionary and its license to `assets/dict/` (`en_US.aff`,
  `en_US.dic`, `LICENSE`)

---

## Phase 2: Foundational

**⚠️ No user story work can begin until this phase is complete.**

- [ ] T004 Implement the `Error` enum in `src/error.rs`. Every variant MUST have a `help()` line
  (Principle II). Also implement `Warning` per data-model.md `Warning`.
- [ ] T005 Implement `src/main.rs`:
  - the clap `render <DOCUMENT>` command;
  - printing of warnings and errors to stderr, and stdout messages, in the contracts/cli.md
    formats;
  - exit codes 0, 1 and 2 per contracts/cli.md.
- [ ] T006 [P] Implement front matter parsing in `src/document/frontmatter.rs` (TOML between `+++`
  lines):
  - fields `FrontMatter.doc_type`, `FrontMatter.style`, `FrontMatter.keywords` and
    `FrontMatter.fields`, per data-model.md;
  - the rules in contracts/files.md "Front matter".
- [ ] T007 [P] Implement markdown → blocks in `src/document/markdown.rs`, using `pulldown-cmark`
  `offset_iter`:
  - produce `Block` per data-model.md, including `Block.level` (1..=3) and `Block.line`;
  - produce `Inline` spans with bold, italic and link;
  - apply smart punctuation (FR-003a) and the table header rule (FR-003b);
  - reject every other element with an error naming its line (FR-003);
  - make an empty result an error (data-model.md `Document.blocks`).
- [ ] T008 Implement `src/document/mod.rs`, which assembles `Document`, and
  `src/document/doctype.rs`:
  - type inference from the file name (FR-004a), producing `DocType`;
  - the default from `StyleName` to `DocType` (data-model.md `DocType` / `StyleName`).

**Checkpoint**: any document parses or fails with a line-numbered error.

---

## Phase 3: User Story 1 — Render a resume (P1) 🎯 MVP

**Goal**: `copyholder render <doc>` writes a justified, hyphenated PDF next to the source for every
built-in style.

**Independent Test**: render each `samples/*.md`. A PDF appears, it is within its page limit, and
the source is byte-identical to before.

- [ ] T009 [P] [US1] Implement the template schema in `src/template/schema.rs`:
  - serde structs with `deny_unknown_fields`, per contracts/files.md "Template";
  - fields `TemplateSettings.*`, `TextStyle.shape` (italic xor slanted), `Row.space_before` and
    `Row.spread`, per data-model.md;
  - resolve every style reference when the template loads.
- [ ] T010 [US1] Implement slot text parsing (`{field}`, `{page}`, `{{`, `\n`) into
  data-model.md `Row` `Slot.lines` in `src/template/slots.rs`. A missing field is an error naming
  the field and the template; an unused field is a warning.
- [ ] T011 [US1] Implement template lookup in `src/template/lookup.rs`:
  - the lookup chain (FR-005a), setting data-model.md `Template.source`;
  - built-ins embedded with `include_str!`;
  - the list of available styles for errors.
- [ ] T012 [P] [US1] Write the built-in templates in `assets/templates/`:
  - `farmer-resume.toml` and `farmer-cover.toml` exactly as in contracts/files.md;
  - `resume.toml`, `cover-letter.toml` and `notes.toml` as described in contracts/files.md
    "Other rules", with Latin Modern 9.96 pt and 1" margins. Notes have no header rows, so they
    need no front matter.
- [ ] T013 [P] [US1] Implement style → face resolution in `src/layout/faces.rs`:
  - embed the fonts with `include_bytes!`;
  - use 12 pt optical sizes at 11.5 pt and above;
  - make unsupported combinations an error (FR-005d).
- [ ] T014 [P] [US1] Implement word shaping with `rustybuzz` (`liga`, `kern`) and cluster mapping
  in `src/layout/shape.rs`. A missing glyph is an error naming the line.
- [ ] T015 [US1] Implement Knuth–Plass paragraph breaking in `src/layout/linebreak.rs`:
  - `hypher` hyphenation, TeX glue, penalties and sentence spacing, per research.md;
  - the FR-007b rules;
  - overfull words on a line of their own;
  - unit cases with known TeX breaks.
- [ ] T016 [US1] Implement justification in `src/layout/justify.rs` (FR-007a):
  - stretched space glyphs;
  - a ragged last line;
  - the soft-hyphen text mapping for hyphens.
- [ ] T017 [US1] Implement header layout in `src/layout/header.rs`:
  - first-page rows: left, center and right slots, spread rows, multi-line slots, and an overlap
    error;
  - the running header with `{page}`;
  - the closing rows.
- [ ] T018 [US1] Implement pagination in `src/layout/paginate.rs`:
  - the vertical spacing rules and `top_skip` from contracts/files.md;
  - first-page and later-page margins and the header gap (data-model.md `PageSpec.margins`,
    `PageSpec.header_gap`);
  - keeping each section together (data-model.md `Section`, FR-006), including gluing a section
    that is only a heading to the next one, and the notes split warning;
  - the closing block kept together;
  - bullet and table geometry;
  - `Layout.overflow_lines`, per data-model.md.
- [ ] T019 [US1] Implement the PDF writer in `src/pdf.rs`:
  - draw glyph runs with `krilla` `draw_glyphs`;
  - add link annotations in `link_color`;
  - make output deterministic: fixed `document_id` from the input hash and no dates (FR-011).
- [ ] T020 [US1] Implement the pipeline in `src/render.rs` (parse → template → layout → PDF), with
  an atomic write through `tempfile` `persist`. A read-only folder is an error, and the old PDF is
  left unchanged.
- [ ] T021 [P] [US1] Write the generic samples in `samples/`, per plan.md "Samples":
  - `resume.md`, which exactly fills 1 page;
  - `resume-farmer.md`, which fills 2 pages with the specimen's structure;
  - `cover-letter.md`, `cover-letter-farmer.md` and `notes.md`.
- [ ] T022 [US1] Add a layout fidelity test in `src/layout/fidelity.rs` (`#[cfg(test)]`). It
  renders the farmer samples, reads the PDF with `lopdf`, and asserts SC-006 against the
  contracts/files.md values.
- [ ] T023 [US1] Add a test in `src/render.rs` that renders every sample twice and asserts
  byte-identical output (SC-004) and an unchanged source (SC-003). It also asserts that the
  two-page `resume-farmer` PDF is under 100 KB and renders in under 1 s in a release build
  (SC-005). The timing assertion runs only under `--release` (`cfg(not(debug_assertions))`).

**Checkpoint**: MVP. Every sample renders correctly.

---

## Phase 4: User Story 2 — Keywords are findable (P2)

**Independent Test**: extract text and metadata from a rendered sample. Every keyword is present.

- [ ] T024 [US2] Write `FrontMatter.keywords` (data-model.md) to the PDF metadata in `src/pdf.rs`
- [ ] T025 [US2] Pass the keywords to `src/layout/linebreak.rs` as words that must never be
  hyphenated (FR-007b)
- [ ] T026 [US2] Add a test in `src/pdf.rs`. It uses `pdf-extract` to assert that every keyword
  appears in the text and the metadata, and that hyphenated words rejoin (SC-002). If rejoining
  fails, apply the research.md fallback.

---

## Phase 5: User Story 3 — Over the limit is caught (P3)

**Independent Test**: render `samples/resume.md` with one extra line while an older PDF exists.

- [ ] T027 [US3] Raise the over-limit error from `Layout.overflow_lines` (data-model.md) in
  `src/render.rs`, before any write. The message gives N and suggests trimming (FR-009).
- [ ] T028 [US3] Add a test in `src/render.rs`. It asserts the reported N for +1 and +5 lines, and
  that the earlier PDF's bytes are unchanged.

---

## Phase 6: User Story 4 — Spelling warnings (P4)

**Independent Test**: render a sample with a misspelling, then again after adding the word to
`.copyholder/dictionary.txt`.

- [ ] T029 [P] [US4] Implement the spell module in `src/spell/mod.rs`:
  - a `SpellChecker` trait;
  - body-text word extraction with line numbers, skipping URLs and words with digits;
  - project and user dictionary loading and merging (contracts/files.md "Lookup");
  - result filtering.
- [ ] T030 [P] [US4] Implement `src/spell/hunspell.rs` (`spellbook` with the embedded en_US
  dictionary)
- [ ] T031 [P] [US4] Implement `src/spell/macos.rs` (`cfg(target_os = "macos")`, `NSSpellChecker`):
  - fix `en_US` and turn automatic language detection off;
  - stop when the scan wraps around, and handle UTF-16 ranges;
  - fall back to hunspell when `setLanguage` fails (research.md).
- [ ] T032 [US4] Wire spelling warnings into `src/render.rs`. They never block rendering (FR-008).

---

## Phase 7: User Story 5 — Unchanged source is skipped (P5)

**Independent Test**: render twice. The second run prints "up to date", and the PDF's modified time
is unchanged.

- [ ] T033 [US5] Implement `RenderRecord` (data-model.md `RenderRecord.input_hash`,
  `RenderRecord.pdf_hash`) in `src/cache.rs`, keyed per research.md "Up to date" and stored in the
  user cache directory
- [ ] T034 [US5] Short-circuit to UpToDate in `src/render.rs` (FR-010), after parsing and spell
  checking but before layout, so warnings still print (contracts/cli.md). Also test that changing
  the source, the template, the resolved template path, or the PDF triggers a re-render.

---

## Phase 8: User Story 6 — Unsupported markdown is reported (P6)

**Independent Test**: add a code block, an image and a three-column table to a sample. Each one
gives an error with its line.

- [ ] T035 [US6] Extend the tests in `src/document/markdown.rs`:
  - one test for every rejected element kind;
  - the table column count message;
  - error `help()` lines that list the supported elements.

---

## Phase 9: Polish

- [ ] T036 Add `tests/cli.rs` (`assert_cmd`). It covers only exit codes and stdout/stderr wiring
  for success, up to date, an error, and bad usage (contracts/cli.md).
- [ ] T037 [P] Add `copyholder render` usage, template locations and the font licenses to
  `README.md`
- [ ] T038 Run the quickstart.md gate (`CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets
  --all-features`, `cargo test`, `cargo test --release` for the SC-005 timing check, `cargo llvm-cov`)
  and the manual checks. Fix every finding.

---

## Dependencies

- Setup → Foundational → US1.
- US2–US6 each depend only on US1.
- In US4, T029–T031 can start right after Foundational. Only T032 needs T020.
- Within US1:
  - T009 → T010 → T011.
  - T013 → T014 → T015 → T016.
  - T010 and T014 → T017.
  - T016 and T017 → T018 → T019 → T020.
  - T020, T012 and T021 → T022 and T023.

## Parallel examples

- Setup: T002 ∥ T003.
- Foundational: T006 ∥ T007.
- US1: T009 ∥ T012 ∥ T013 ∥ T021 to start, then T015 ∥ T017.
- After US1, stories can run in parallel only where they touch different files. Tasks that edit
  the same file run one at a time, in ID order:
  - `src/pdf.rs`: T024, T026;
  - `src/render.rs`: T027, T028, T032, T034.
- Within US4: T029 ∥ T030 ∥ T031.

## Implementation strategy

1. MVP: Phases 1–3. Validate with T022 and T023 and the quickstart story-1 rows.
2. Add US2 and US3 next, since they protect the output's usefulness. Then US4–US6.
3. Finish with Phase 9. Work isn't done until T038 passes.
