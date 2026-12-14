# Tasks: Backport a Tailored Document into the Bank

**Input**: `specs/005-bank-backport/`, which holds plan.md, spec.md, research.md,
data-model.md, contracts/cli.md, contracts/model-answer.md and quickstart.md.

**Tests**: Constitution Principle III applies to every task. Each task includes in-module
`#[cfg(test)]` unit tests covering its public functions and error paths. No test uses the
network, a real model or a key. Test data is generic (Foo Bar, Qux Corp, 1970s dates).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: the user story the task serves (US1–US6)

---

## Phase 1: Setup

- [X] T001 Add `pub mod bank;` to `src/lib.rs`, with empty modules following the plan.md
  structure under `src/bank/`. Add an empty `assets/prompts/bank.md`.

---

## Phase 2: Foundational (blocks every story)

These generalise `review`'s shared pieces (research R1). Feature 3's existing tests must still
pass unchanged, apart from call sites.

- [X] T002 [P] In `src/review/mod.rs`, make `ask_model` take `schema: &Value` and
  `parse: fn(&str) -> Result<T, String>`, and make it `pub(crate)`. Make `provider()`
  `pub(crate)` too. Update `review()`'s call.
- [X] T003 [P] In `src/review/consent.rs`, add `preview_items(command, provider, model, items:
  &[(String, usize)])`, which lists each item with its size. Make `preview()` a wrapper that
  passes `review` and its sources. Test the new layout (contracts/cli.md "Consent preview").
- [X] T004 [P] In `src/review/prompt.rs`, make `instructions(locations, name)` look up
  `prompts/<name>.md`, falling back to the built-in prompt for that name. Update `review()`'s
  call to pass `"review"`.
- [X] T005 [P] In `src/review/patch.rs`, make `write(document, patch, suffix)` name the file
  `<stem>.<suffix>.patch` or `<stem>.<suffix>-N.patch`. Pass `"review"` from `review()`. Add a
  test that the `bank` and `review` names don't collide.
- [X] T006 [P] In `src/review/checks.rs`, make `tokens`, `contains_word` and the fact-token set
  builder `pub(crate)`. Expose a `Facts` helper with:
  - `in_bank(token)`;
  - `in_job(token)`;
  - `is_initial` handling, as Feature 3 has it.
- [X] T007 [P] In `src/patch/notes.rs`, accept both the `copyholder review of ` and
  `copyholder bank of ` headers. Parse an optional file before `line`
  (`N. bank/bullets.markdown line 3: …`), and make `for_line(file, line)` prefer notes for that
  file (research R7). Update `src/patch/select.rs` to pass the block's file. Test a two-file bank
  patch in `apply -i` (note matching).
- [X] T008 Write `src/bank/answer.rs`, per contracts/model-answer.md:
  - `BankFile` (data-model.md `BankFile`), with its file name and title;
  - `BankChange` (data-model.md `BankChange.file`, `.heading`, `.kind`, `.replaces`, `.line`,
    `.candidate`, `.quote`, `.reason`);
  - `schema()` and `parse()` (tolerating a ``` fence, as `review` does).

  Test a good answer, each missing field, an unknown `file`, and a multi-line `line`.

---

## Phase 3: User Story 1 - A bank patch, never a changed file (P1) 🎯 MVP

**Goal**: `copyholder bank` writes a checked multi-file patch against `bank/` and changes nothing
else.

**Independent Test**: a canned answer with one new bullet gives `resume.bank.patch`. The bank and
the document are byte-identical afterwards, and the patch passes `git apply --check` from the
workspace root.

- [X] T009 [P] [US1] Write `src/bank/edit.rs`, following research R6:
  - `apply(texts: &BTreeMap<BankFile, Option<String>>, kept: &[&Checked]) -> BTreeMap<BankFile,
    String>` (a rewrite replaces in place; a new line goes under its heading, before
    `## NEVER USE`; a missing heading or file is created);
  - `diff(old, new)`, giving `a/bank/…` and `b/bank/…` diffs, or `/dev/null` for a new file;
  - `check(root_texts, patch, expected)`, which runs `patch::apply` in a temporary folder.

  Tests: insertion under an existing heading, the top section, a new heading before NEVER USE, a
  file with no NEVER USE section, a new file, and a rewrite. Also check each patch with
  `git apply --check` in a temporary folder (SC-002).
- [X] T010 [US1] Write `src/bank/mod.rs`:
  - `bank(document, env) -> Outcome` (data-model.md `Outcome.observations`, `.candidates`,
    `.checked`, `.patch`, `.warnings`), following the data-model.md "Flow". It reuses `Env`,
    `Sources::gather`, `ReviewConfig::load`, consent with the command `bank`, `provider()` and
    `ask_model`.
  - Notes in research R7's format, written with `review::patch::write(doc, text, "bank")`.
  - A first `check()` that keeps every change whose `quote` matches its candidate. The full
    checks come in T013–T016.
  - Test through the fake `Transport`: the document and bank are unchanged (SC-001), and the
    patch exists and applies.
- [X] T011 [US1] Add `report(outcome, document, cwd_root)` in `src/bank/mod.rs`, producing
  contracts/cli.md "Output", including `apply -C <workspace>`. Add `Bank { document, --yes }` to
  `src/main.rs`, reusing `review_command`'s env setup. Write the built-in prompt
  `assets/prompts/bank.md` (placement, rewrite against new, quoting, never inventing, NEVER
  USE). Make `prompt::render`'s bank equivalent send only the bank files, NEVER USE and the
  numbered candidates (research R3).

---

## Phase 4: User Story 2 - Only new wording (P2)

**Goal**: only lines the bank lacks are sent; none means no request.

**Independent Test**: a copy of the bank resume gives `nothing to bank`. The fake transport
records no request, and consent isn't asked (SC-004).

- [X] T012 [P] [US2] Write `src/bank/candidates.rs`:
  - `words(line)` and `find(document, bank_files) -> Vec<Candidate>` (data-model.md
    `Candidate.line`, `.text`), following research R2.
  - Tests: front matter, headings and blank lines are skipped; case, spacing, punctuation and
    list markers are ignored; a shortened bank bullet isn't a candidate; repeated text is one
    candidate; the bank resume counts.
- [X] T013 [US2] In `src/bank/mod.rs`, stop before consent when there are no candidates.
  Unsourced changes (R5 rule 1) are dropped. Test SC-004 through the fake transport.

---

## Phase 5: User Story 3 - Rewrites replace (P3)

**Goal**: a rewrite replaces the bank item it names, and a near-duplicate is never added.

**Independent Test**: after applying the patch, the reworded bullet appears exactly once
(SC-005).

- [X] T014 [US3] Write `src/bank/checks.rs`, with `check(changes, candidates, texts, facts) ->
  Vec<Checked>` (data-model.md `Checked.verdict`). It applies R5 rules 1–4 and 7, plus the
  duplicate-candidate rule. Tests:
  - a rewrite whose `replaces` matches zero or two times;
  - `replaces` inside a NEVER USE section;
  - a new line with a ratio of 0.75 or more against an item, and one just below;
  - a second change for the same candidate;
  - SC-005 end to end with `edit.rs`.

---

## Phase 6: User Story 4 - Right file, right heading (P4)

**Goal**: additions land in the right file under the right heading, never inside NEVER USE.

**Independent Test**: a profile goes to `profiles.markdown`; a bullet goes under "Qux Corp" in
`bullets.markdown`; a new heading is reported as one.

- [X] T015 [US4] In `src/bank/edit.rs` and `src/bank/mod.rs`, set
  `Verdict::Kept { new_heading }` (data-model.md `Checked.verdict`) and show "(new heading)" in
  the report and the notes. Headings match ignoring case and surrounding spaces. Tests: both
  files in one patch; a heading matched in a different case; a NEVER USE heading never treated as
  a target.

---

## Phase 7: User Story 5 - NEVER USE and invented facts are dropped (P5)

**Goal**: R5 rules 5–6.

**Independent Test**: seeded `Kubernetes` and `Kafka` lines are dropped with contracts/cli.md's
reasons, and no written patch contains them (SC-003).

- [X] T016 [US5] Extend `src/bank/checks.rs` with R5 rules 5 and 6, using T006's `Facts`. The job
  description comes from `Sources` (Job kind). Tests:
  - a NEVER USE item from each bank file;
  - a name that is only in the job description (dropped even though the document has it);
  - a figure in neither the bank nor the quote;
  - a document-only fact, which is kept (clarification 1);
  - a rewrite that drops a figure, which is kept (clarification 3).

---

## Phase 8: User Story 6 - Nothing to bank (P6)

**Goal**: no surviving change means no patch.

**Independent Test**: every change dropped gives `nothing to bank`, with the dropped list printed
and no file written.

- [X] T017 [US6] In `src/bank/mod.rs`, end with `nothing to bank` when nothing is kept. Test
  `report()` in both empty cases (no candidates; all dropped).

---

## Phase 9: Polish

- [X] T018 Add `sample_then_bank_writes_a_patch_that_applies` to `tests/cli.rs`:
  - make a sample, edit the application resume, and run `bank --yes` against the fake Ollama
    server with a canned answer;
  - run the printed `apply:` command, check the bank changed as expected, and check that
    `git apply --check` would have passed.
- [X] T019 [P] README: add a "Bank" section with the command, what is sent, the drop reasons and
  the apply command. Link to this feature's contract.
- [X] T020 Run quickstart.md's manual steps in the scratchpad against the real model.
- [X] T021 Run the gates: `CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets --all-features`
  and `cargo test --all-targets --all-features`. Check `cargo llvm-cov` doesn't lower overall
  coverage.

---

## Dependencies

- Setup comes first. T002–T007 can run in parallel; T008 needs T001.
- US1: T009 needs T008. T010 needs T002–T005 and T009. T011 needs T010.
- US2: T012 can start after Setup. T013 needs T010 and T012.
- US3: T014 needs T008, T012 and T006.
- US4: T015 needs T014.
- US5: T016 needs T014 and T006.
- US6: T017 needs T013.
- Polish comes last.

## Parallel Examples

- Foundational: T002, T003, T004, T005, T006 and T007 touch different files.
- After T008: T009 (edit.rs) and T012 (candidates.rs) can run together.

## Implementation Strategy

1. **MVP**: Setup, Foundational and US1. That gives a working, checked bank patch from a canned
   answer.
2. US2 adds candidate finding, which cuts what is sent. Then add the checks in story order
   (US3–US5).
3. US6 is the empty case, then Polish and the gates.
