# Tasks: Fit a Document to Its Page Limit

**Input**: `specs/006-fit-page-limit/`, which holds plan.md, spec.md, research.md, data-model.md,
contracts/cli.md and quickstart.md.

**Tests**: Constitution Principle III applies to every task. Each task includes in-module
`#[cfg(test)]` unit tests covering its public functions and error paths. Layout tests use real
layouts of small generic documents (Foo Bar, Qux Corp, 1970s dates) with the built-in fonts. No
test uses the network, a real model or a key.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: the user story the task serves (US1–US7)

---

## Phase 1: Setup

- [X] T001 Add `pub mod fit;` to `src/lib.rs`, with empty modules following the plan.md
  structure under `src/fit/`. Add an empty `assets/prompts/fit.md`, and add `("fit", …)` to
  `review::prompt`'s `BUILTIN` list in `src/review/prompt.rs`.

---

## Phase 2: Foundational (blocks every story)

Existing `render`, `review` and `bank` tests must still pass unchanged, apart from call sites.

- [X] T002 [P] In `src/document/markdown.rs` and `src/document/mod.rs`, record each bullet
  item's source line in `Block.item_lines` (research R1). Tests: a list's items, an item that
  wraps over two source lines, and nested markup in an item.
- [X] T003 In `src/layout/paginate.rs`, add `PlacedLine.origin` (data-model.md `Origin.line`,
  `Origin.last`), carried through `VLine`. Set it for headings, paragraphs and bullet items, and
  leave it `None` for the header, running header, closing and table lines. Tests: `last` is set
  on exactly one placed line per item, including an item split across a page break; existing
  layouts are otherwise unchanged.
- [X] T004 [P] In `src/template/schema.rs`, add the optional `[[keep_on_page]]` table
  (data-model.md `KeepOnPage.heading`, `KeepOnPage.child`, `KeepOnPage.page`). `page = 0` or
  `child = 0` is a template error with `help()`. Tests: a template without it still loads
  (FR-003); one rule; two rules; each invalid value; `render` ignores the rules.
- [X] T005 [P] In `src/review/checks.rs`, make `locate` and the NEVER USE check `pub(crate)`,
  the latter as a function over the bank's NEVER USE items and the added lines. Update
  `review`'s own call.
- [X] T006 Write `src/fit/answer.rs`: `Answer { observations, changes }` with `Change { find,
  replace, reason }`, plus `schema()` and `parse()` (tolerating a ``` fence through
  `answer::strip_fence`). Tests: a good answer, each missing field, a truncated answer.
- [X] T007 Write `src/fit/measure.rs` per research R1–R3:
  - `layout(text, path, ctx) -> Layout`, using the same pipeline as `render_with` (factor a
    shared helper out of `src/render.rs` so the two can't drift);
  - `measure(layout, document, rules) -> Measure` (data-model.md `Measure.lines_used`,
    `Measure.problems`, and every `Problem` variant).

  Tests on real layouts: `Over` equals `render`'s `OverLimit` lines (SC-005); a one-word and a
  two-word last line are `Short`, a three-word one isn't, and a one-line item never is; lines
  used excludes the header and running header; equal text gives equal measures.

---

## Phase 3: User Story 1 - A patch that fits, never a changed file (P1) 🎯 MVP

**Goal**: `copyholder fit` writes a checked `<stem>.fit.patch` and changes nothing else.

**Independent Test**: a document 3 lines over its 2-page limit and a canned answer give
`resume.fit.patch`. The document is byte-identical afterwards, and rendering the patched copy
gives no page-limit error.

- [X] T008 [US1] Write `src/fit/rounds.rs`, with one round: apply each change alone to the
  current copy, lay it out, and keep it if lines used drop (data-model.md `Cut.change`,
  `Cut.round`, `Cut.verdict`). Tests: a cut that saves a line is kept; the copy carries kept cuts forward.
- [X] T009 [US1] Write `src/fit/mod.rs`:
  - `fit(document, env) -> Outcome` (data-model.md `Outcome.before`, `Outcome.after`,
    `Outcome.cuts`, `Outcome.patch`, `Outcome.warnings`), following data-model.md "Flow" with
    one round. It reuses `Env`, `ReviewConfig::load`, consent with the command `fit`,
    `provider()` and `ask_model`.
  - Notes in research R7's format, the diff of the original against the final copy, checked
    with `review::patch::check` and written with `review::patch::write(doc, text, "fit")`.
  - Tests through the fake `Transport`: the document is unchanged (SC-001); the patch applies
    (SC-002); the patched copy renders without `OverLimit` (SC-003); an earlier
    `resume.fit.patch` gives `resume.fit-2.patch`.
- [X] T010 [US1] Add `report(outcome, document, cwd_root)` in `src/fit/mod.rs`, producing
  contracts/cli.md "Output", including `view:` and `apply -C <workspace>`. Add `Fit { document,
  --yes }` to `src/main.rs`, sharing `model_command`. Write the built-in prompt
  `assets/prompts/fit.md` (cuts only, never a whole item, front matter and tables untouched,
  NEVER USE, prefer short last lines). The request carries the document with line numbers, the
  problems and the candidates.

---

## Phase 4: User Story 2 - Measured, not guessed (P2)

**Goal**: the report lists every measured problem, and the model sees the candidates.

**Independent Test**: for a document `render` reports as N lines over, `before:` says N, and
lists each short last line with its document line and words.

- [X] T011 [US2] In `src/fit/measure.rs`, add `Problem` display text for `before:`/`after:`
  lines and the prompt's numbered problem list, and `candidates(measure)` (the items ending in a
  short last line, by document line). In `src/fit/mod.rs`, put the candidates in the request.
  Tests: the `before:` line for each problem kind, and for no page limit in the template
  (only short last lines and rules count).

---

## Phase 5: User Story 3 - Every saved line is checked (P3)

**Goal**: cuts that save nothing or make a new problem are dropped; leftovers are tried as a
group; up to 3 rounds.

**Independent Test**: a cut that removes words but saves no line is dropped as "saves no line",
and a cut that leaves a new short last line is dropped.

- [X] T012 [US3] Extend `src/fit/rounds.rs` per research R5:
  - keep a cut also when a short last line goes away; drop it if it adds a short last line or
    a heading alone at the bottom;
  - try the leftovers together and keep them as a group (data-model.md `Cut.verdict` `group`),
    otherwise drop each as "saves no line";
  - in `src/fit/mod.rs`, run up to 3 rounds, stopping when the measure has no problems.

  Tests: a cut fixing one short line and creating another is dropped; two cuts that save a line
  only together are kept as a group, with the notes reading `with changes M–N`; a second round
  starts from the kept copy; rounds stop early when it fits.

---

## Phase 6: User Story 4 - Placement rules hold (P4)

**Goal**: keep-on-page rules are measured, reported and never broken by a kept cut.

**Independent Test**: with a rule for the first job under "Experience", the patched document's
first job ends on page 1.

- [X] T013 [US4] In `src/fit/measure.rs`, resolve each `KeepOnPage` to a section (heading by
  text ignoring case, then the `child`th subsection) and report `Placement`, `Alone` and
  `RuleSkipped`. In `src/fit/rounds.rs`, drop a cut that newly breaks a rule. In
  `src/fit/mod.rs`, print `RuleSkipped` as a stderr warning. Tests: a rule held and broken; a
  missing heading and a missing child warn; a section too long for one page is reported and the
  run continues; a heading alone at the bottom; a cut pulling a lone heading's section together
  counts as helping.

---

## Phase 7: User Story 5 - Cuts only (P5)

**Goal**: research R6's static checks run before any layout.

**Independent Test**: an answer adding a word missing from its line, or a NEVER USE item, has
that change dropped and reported.

- [X] T014 [P] [US5] Write `src/fit/patterns.rs`: `load(bank_files) -> Vec<Pattern>`
  (data-model.md `Pattern.long`, `Pattern.short`, `Pattern.saved`, `Pattern.file`), per
  research R4. Add them to the request after the instructions, and list `shortening patterns
  from N bank files` in the consent preview through `consent::preview_items`. Tests: a two- and a
  three-column table; heading in any case and level; the header row skipped; empty cells
  skipped; no section gives no patterns.
- [X] T015 [US5] Write `src/fit/checks.rs`: `check(changes, document, patterns, never_use) ->
  Vec<Cut>` applying research R6 rules 1–6 in order, and call it in `src/fit/mod.rs` before
  `rounds`. Tests: each rule's drop reason as in contracts/cli.md; a pattern's short word kept
  only where its long form is in the replaced text (SC-004); a change to the header block's
  front matter and to a table.

---

## Phase 8: User Story 6 - Already fits (P6)

**Goal**: nothing wrong means nothing sent.

**Independent Test**: a document within its limit prints `already fits`; the fake transport
records no request, and consent isn't asked.

- [X] T016 [US6] In `src/fit/mod.rs`, stop before consent when the first measure has no
  problems, and end with `no cuts helped` when nothing is kept. Test both through the fake
  transport.

---

## Phase 9: User Story 7 - Can't fit (P7)

**Goal**: after the last round, write what helped and exit 1.

**Independent Test**: a document no canned cut can fit writes the patch with the cuts that
helped, and the command exits 1 with the lines still over.

- [X] T017 [US7] Add `Error::StillOver { file, lines }` with `help()` to `src/error.rs`
  (contracts/cli.md "Errors"). In `src/main.rs`, print the report and then return it when the
  final measure still has `Over`. Tests: the message and help; the patch is written before the
  error.

---

## Phase 10: Polish

- [X] T018 Add `fit_writes_a_patch_that_renders_within_the_limit` to `tests/cli.rs`: lengthen
  the sample resume, run `fit --yes` against the fake Ollama server with a canned answer, run
  the printed `apply:` command, then `render` with no page-limit error.
- [X] T019 [P] README: add a "Fit" section with the command, the `[[keep_on_page]]` setting, the
  `Shortening patterns` table and the exit status. Link to this feature's contract.
- [X] T020 Run quickstart.md's manual steps in the scratchpad against the real model.
- [X] T021 Run the gates: `CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets --all-features`
  and `cargo test --all-targets --all-features`. Check `cargo llvm-cov` doesn't lower overall
  coverage.

---

## Dependencies

- Setup comes first. T002, T004 and T005 can run in parallel. T003 needs T002. T006 needs T001.
  T007 needs T003 and T004.
- US1: T008 needs T007. T009 needs T005, T006 and T008. T010 needs T009.
- US2: T011 needs T009.
- US3: T012 needs T009.
- US4: T013 needs T012.
- US5: T014 can start after Setup. T015 needs T005, T009 and T014.
- US6: T016 needs T009. US7: T017 needs T010.
- Polish comes last.

## Parallel Examples

- Foundational: T002, T004 and T005 touch different files.
- After T009: T011 (measure.rs), T014 (patterns.rs) and T016 (mod.rs) touch different code;
  T014 can start even earlier.

## Implementation Strategy

1. **MVP**: Setup, Foundational and US1. That gives a working, checked fit patch from a canned
   answer, measured with the real layout.
2. US2 adds the report and candidates. Then US3 makes the keep test strict and adds rounds.
3. US4 adds placement rules, US5 the static checks, then the empty and can't-fit cases, then
   Polish and the gates.
