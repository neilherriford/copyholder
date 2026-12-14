# Tasks: Review a Document and Suggest Changes as a Patch

**Input**: `specs/003-review-patch/`, which holds plan.md, spec.md, research.md, data-model.md,
contracts/cli.md, contracts/model-answer.md and quickstart.md.

**Tests**: Constitution Principle III applies to every task. Each task includes in-module
`#[cfg(test)]` unit tests covering its public functions and error paths. No test uses the
network, a real model or an API key. Providers are tested through a fake `Transport`.

**Order note**: consent is built in Foundational, not left for User Story 5. That way no build
of this feature can ever send data without consent (SC-004).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: the user story the task serves (US1–US7)

---

## Phase 1: Setup

- [X] T001 Add `ureq` 3 (default features), `serde_json` and `similar` to `Cargo.toml`. Add
  `pub mod review;` to `src/lib.rs`, with empty modules following the plan.md structure under
  `src/review/`.

---

## Phase 2: Foundational (blocks every story)

- [X] T002 [P] Add an `Error` variant with `help()` to `src/error.rs` for every row of
  contracts/cli.md "Errors". The help for "no config" shows the example config. No variant may
  hold the API key.
- [X] T003 [P] Implement `ReviewConfig` in `src/review/config.rs`, with each field and default
  from data-model.md (`ReviewConfig.provider`, `.model`, `.api_key_env`, `.effort`, `.url`,
  `.context`, `.max_input`, `.timeout_secs`).
  - Load it from `[review]` in `config.toml`, using the lookup chain in
    `template::lookup::Locations`.
  - Reject unknown keys. Give `api_key` its own error.
  - `key()` reads the environment variable named by `api_key_env`. Write a test showing that
    `Debug` output never includes the key.
- [X] T004 [P] Implement source gathering in `src/review/sources.rs`
  (data-model.md `Source.kind`, `Source.path`, `Source.text`):
  - the document, every bank file, `jd.markdown`, and `about.markdown` when not empty;
  - the NEVER USE list items under any `NEVER USE` heading (data-model.md `NeverUse.item`,
    `NeverUse.file`);
  - the kind mapping in data-model.md `Source.kind` (`work-history.markdown` is `WorkHistory`);
  - errors for a missing or empty `jd.markdown` and for no bank;
  - a warning for a bank file that has no NEVER USE section, except the bank resume.
- [X] T005 [P] Implement the answer schema and parsing in `src/review/answer.rs`
  (data-model.md `Answer.observations`, `Answer.actions`, `Answer.changes`, and `Change.find`,
  `.replace`, `.reason`, `.source_kind`, `.source_file`, `.quote`), following
  contracts/model-answer.md.
- [X] T006 [P] Write the prompt for `src/review/prompt.rs`:
  - the built-in `assets/prompts/review.md`, with the rules in research.md "Prompt";
  - an override at `prompts/review.md`, found through the lookup chain;
  - a renderer that lists every source with its file name and line numbers.
- [X] T007 [P] Implement `src/review/provider/mod.rs`:
  - a `Provider` trait (send a prompt and schema, get back the answer text or a typed error);
  - a `Transport` trait, with a `ureq` implementation and a fake for tests;
  - retries following research.md "Providers", with a sleep that tests can replace.
- [X] T008 Implement consent in `src/review/consent.rs` (data-model.md
  `ConsentRecord.workspace`, `.provider`, `.model`), stored in
  `<user data dir>/copyholder/consent.toml`.
  - The preview follows contracts/cli.md and goes to stderr. The question is asked through a
    trait, so tests can answer it.
  - `--yes` gives consent and records it. With no terminal and no `--yes`, it's an error.
  - Tests: a recorded consent isn't asked again; a different model is asked again.

**Checkpoint**: the config, sources, prompt, answer parsing, transport and consent all pass their
unit tests.

---

## Phase 3: User Story 1 - Get a patch, never a changed file (P1) 🎯 MVP

**Goal / Independent Test**: spec User Story 1.

- [X] T009 [P] [US1] Implement the Ollama provider in `src/review/provider/ollama.rs`, following
  research.md "Providers" and "Ollama cut-off":
  - the `/api/show` limit check;
  - a request with `format`, `think: false`, `num_ctx`, `temperature: 0` and `seed: 0`;
  - `done_reason == "length"` treated as truncated, and the cut-off rule as measured.

  Tests use the fake transport, including a reply where `prompt_eval_count` is above
  `context`, which counts as complete.
- [X] T010 [P] [US1] Implement the patch in `src/review/patch.rs`:
  - apply the kept changes in memory;
  - build the unified diff with `similar`, using `a/<file>` and `b/<file>` headers, with the
    notes block before them (contracts/cli.md);
  - run `git apply --check` on a temporary copy;
  - write with `persist_noclobber` to `<stem>.review.patch` or the next free
    `<stem>.review-N.patch`;
  - an error when `git` is missing.

  Tests: the patch applies; an existing patch is never overwritten; the document is unchanged.
- [X] T011 [US1] Implement `check()` in `src/review/checks.rs`. It returns data-model.md
  `Verdict` for each change (`Verdict.Kept.cited`, `Verdict.Dropped.reason`), with the first two
  rules of contracts/model-answer.md: `find` matches whole lines exactly once, and changes don't
  overlap. Locate the quote in its source here to fill `Kept.cited`; T016 adds the drop when it
  isn't found.
- [X] T012 [US1] Implement `review()` in `src/review/mod.rs`, in this order:
  1. discover the workspace;
  2. load the sources and the config;
  3. check that `git` exists and that the input isn't too large (research.md "Too large");
  4. get consent;
  5. send the prompt;
  6. parse the answer, asking once more if it's truncated or malformed;
  7. check each change;
  8. write the patch.

  It returns an `Outcome` with the observations, actions, kept and dropped changes, and the
  patch path. Tests use a stub provider and show that the document stays byte-identical
  (SC-002) and that the patch passes the check (SC-001).
- [X] T013 [US1] Add `review <DOCUMENT> [--yes]` to `src/main.rs`. It prints the stdout format in
  contracts/cli.md, and errors use the existing error block.

**Checkpoint**: `review` produces a checked patch with Ollama, and the document is unchanged.

---

## Phase 4: User Story 2 - The bank comes first (P2)

- [X] T014 [US2] In `src/review/checks.rs`, set data-model.md `Verdict.Kept.reworded_bank_item`
  on a change whose source kind is `bank` when no added line
  contains the quote word for word. Make sure the prompt states "bank first, word for word".
  Test with a bank bullet that's used word for word and one that's reworded.

## Phase 5: User Story 3 - NEVER USE is enforced (P3)

- [X] T015 [US3] In `src/review/checks.rs`, drop any change whose added line contains a NEVER
  USE item: whole word, ignoring case, and naming the item and its file (FR-007). For SC-003,
  test a set of seeded answers and check that no kept change contains an item.

## Phase 6: User Story 4 - Unsourced claims are dropped (P4)

- [X] T016 [US4] In `src/review/checks.rs`, drop a change when its source kind is `none`, or when
  its quote isn't in the named source after normalising whitespace (FR-005). The `cited` line is
  the first line of the quote.
- [X] T017 [US4] In `src/review/checks.rs`, drop a change that adds a number, date or capitalised
  name found in neither the bank nor the document (FR-006). Names in the application's folder
  names pass. Tokens and sentence starts follow research.md "Tokens". For SC-005, test seeded
  answers with invented figures and names, a name found only in `jd.markdown` (dropped), the
  company name from the folder (kept), and a figure moved within the document (kept).

## Phase 7: User Story 5 - Consent (P5)

- [X] T018 [US5] In `src/review/mod.rs`, add tests using a transport that counts requests:
  - when consent is declined, absent, or there's no terminal, zero requests are made and
    nothing is written (SC-004);
  - switching provider asks again.

## Phase 8: User Story 6 - Nothing to suggest (P6)

- [X] T019 [US6] In `src/review/mod.rs` and `src/main.rs`, when no change survives (or none was
  proposed), print the observations, then `no changes to suggest`, write no file, and exit 0.
  Add a test.

## Phase 9: User Story 7 - A fake baseline (P7)

- [X] T020 [P] [US7] Write the sample in `assets/sample/`: eight filled-in bank files, plus
  `corge-systems/senior-backend-engineer/` holding `resume.markdown`, `jd.markdown`,
  `about.markdown` and an empty `coverletter.markdown`. Then write `EXPECTED.markdown`, with
  every trap in the table in research.md "Sample baseline" and its expected outcome. The content
  is realistic but fake (FR-013). The resume must render with the default style.
- [X] T021 [US7] Implement `sample(dir)` in `src/workspace/sample.rs` using the create-only
  `Report`, and add `sample <DIR>` to `src/main.rs`.
  - Next steps: `cd <DIR>`, set up `.copyholder/config.toml`, then
    `copyholder review corge-systems/senior-backend-engineer/resume.markdown`.
  - Tests (SC-006): two runs give identical bytes; a rerun creates nothing; every trap in
    `EXPECTED.markdown` is present in its source file.
- [X] T022 [US7] Write the canned answers in the `src/review/checks.rs` and `src/review/mod.rs`
  tests against the sample files, so the trap outcomes are covered by tests.

## Phase 10: Second provider (US1)

- [X] T023 [US1] Implement the Anthropic provider in `src/review/provider/anthropic.rs`,
  following research.md "Providers":
  - the request: `x-api-key` from `ReviewConfig.api_key_env`, `anthropic-version: 2026-10-21`,
    `max_tokens: 16000`,
    `output_config.format` and `.effort`, and `fallbacks: "default"` with its beta header;
  - `stop_reason` `max_tokens` treated as truncated, and `refusal` as an error;
  - 401, 429 (`retry-after`), 529 and 5xx mapped to errors.

  Tests use the fake transport, and include a check that the key never appears in an error.

## Phase 11: Polish

- [X] T024 [P] Add a test to `tests/cli.rs` with a `TcpListener` server that answers
  `/api/show` and `/api/chat` the way Ollama does. Run `sample`, then `review --yes`, and check
  that the patch is written, `git apply --check` succeeds, and the exit codes are right. This is
  an integration test because the `main.rs` wiring and real HTTP can't be covered by unit tests.
- [X] T025 [P] Add a "Review" section to `README.md`: the config for Claude and Ollama, consent,
  `sample`, and how to apply a patch. Link to the spec instead of repeating it.
- [X] T026 Run quickstart.md against `qwen3.8:27b-mlx` on the sample workspace in a scratch
  folder. Record how the patch compares with `EXPECTED.markdown`. Check coverage with
  `cargo llvm-cov`, then pass both Definition of Done gates.

---

## Dependencies

- Setup comes first, then Foundational (T002–T008).
- US1 (T009–T013) needs Foundational.
- US2, US3 and US4 (T014–T017) each extend `checks.rs`, so they run one after the other, after
  T011.
- US5 (T018) and US6 (T019) need T012.
- US7: T020 can start right after Setup. T021 needs T020, and T022 needs T020 and T011.
- The Anthropic provider (T023) needs only T007.
- Polish comes last.

## Parallel Examples

- Foundational: T002–T007 touch different files and can run together. T008 comes after T003.
- After Foundational: T009 (ollama.rs), T010 (patch.rs), T020 (assets) and T023 (anthropic.rs)
  can run at the same time.

## Implementation Strategy

1. **MVP**: Setup, Foundational and US1 with Ollama. That gives you real reviews on
   `qwen3.8:27b-mlx`, with consent in place from the start.
2. Add the checks in story order (US2–US4). Each one makes the patch stricter.
3. Add US7's sample early if you want to compare reviews while the checks are built.
4. Then the Anthropic provider, Polish, and the gates.
