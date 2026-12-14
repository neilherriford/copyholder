# Tasks: View and Apply Review Patches

**Input**: `specs/004-view-apply/`, which holds plan.md, spec.md, research.md, data-model.md,
contracts/cli.md and quickstart.md.

**Tests**: Constitution Principle III applies to every task. Each task includes in-module
`#[cfg(test)]` unit tests covering its public functions and error paths. Tests ported from bodge
keep their assertions. Only the error type and lint fixes change.

**Source**: "from bodge" means copy the module from `~/development/bodge/src/` (read only, never
write there). Then adapt it: `Error` in place of `String`, no `expect`/`unwrap` outside tests,
pedantic Clippy clean, and every `#[allow]` commented.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: the user story the task serves (US1–US3)

---

## Phase 1: Setup

- [X] T001 Add `diffy = "0.5"` and `colored = "3"` to `Cargo.toml`. Add `pub mod patch;` to
  `src/lib.rs`, with empty modules following the plan.md structure under `src/patch/`.

---

## Phase 2: Foundational (blocks every story)

- [X] T002 [P] Add an `Error` variant with `help()` to `src/error.rs` for every row of
  contracts/cli.md "Errors". Extend `every_error_has_help`.
- [X] T003 [P] Port `diff.rs` from bodge into `src/patch/diff.rs` (`change_blocks`, `ratio`,
  `pair_lines`), with its tests.
- [X] T004 Port `align.rs` from bodge into `src/patch/align.rs` (`tokens`, `align`, `emit`), with
  its tests (needs T003).

---

## Phase 3: User Story 1 - See what a patch changes, word by word (P1) 🎯 MVP

**Goal**: `copyholder view` prints a patch, or two files, aligned by word, with the review notes
first.

**Independent Test**: `view --plain --display-only` on the parity fixture prints exactly the
stored bodge output.

- [X] T005 [P] [US1] Port bodge's `patch.rs` into `src/patch/convert.rs` (`convert`), with its
  tests.
- [X] T006 [P] [US1] Port `render.rs` from bodge into `src/patch/render.rs` (`render`, `Options`,
  `MINIMUM_CONTEXT_CHARACTERS`, `DEFAULT_CONTEXT_CHARACTERS`), with its tests.
- [X] T007 [P] [US1] Write `src/patch/notes.rs`: `split(text) -> (Option<Notes>, &str)` and
  `Notes.items` as `(line, text)` per data-model.md `Notes`, following research R3. Test: a
  review patch, a plain `git diff` with no notes, and a note line without `line N`.
- [X] T008 [US1] In `src/patch/mod.rs`:
  - write `ViewOptions` (data-model.md `ViewOptions.context`, `.show_whitespace`, `.color`);
  - write `view_patch(text, &ViewOptions) -> String`, which prints the notes, a blank line, then
    the rendered output;
  - write `view_files(old, new, &ViewOptions)` (bodge's `compare`);
  - write a `Clipboard` trait with `copy(&str) -> io::Result<()>`, plus a test fake.
- [X] T009 [US1] Add `View` to `src/main.rs`. It takes bodge's `ViewArguments` (clap's range ≥ 5
  on `--context`) and reads `-` from stdin. Choose color as research R8 says. Implement
  `Clipboard` with `pbcopy`, and send the clipboard note to stderr (contracts/cli.md). Read
  errors become `Error`, exit 1.
- [X] T010 [US1] Make the parity fixture:
  - Write `tests/fixtures/parity.patch` as generic Foo Bar text that covers a reworded long line,
    a block of 2 lines against 3, a whitespace-only change and a trailing-space line.
  - Produce `tests/fixtures/parity.expected` once, by running
    `~/development/bodge/target/release/bodge view --plain --display-only`. Write its output in
    the repository only.
  - Also store bodge's output with `--context 5` and with `--show-whitespace`.
  - Add tests to `tests/cli.rs` that compare copyholder's output with each stored file (SC-004).
  - Add a test that an `OLD NEW` pair prints the same blocks.
  - Add a test that a line under 200 characters (SC-003) has its unchanged words in the same
    columns.

---

## Phase 4: User Story 2 - Apply a patch (P2)

**Goal**: `copyholder apply` with bodge's options, plus `-i`.

**Independent Test**: apply a review patch, then `-R`; the document is byte for byte the
original. A patch whose second file fails writes nothing.

- [X] T011 [US2] Port `apply.rs` from bodge into `src/patch/apply.rs`:
  - take `ApplyOptions` (data-model.md `ApplyOptions.strip`, `.check`, `.reverse`, `.directory`)
    instead of clap's `ApplyArguments`, and return `Vec<Step>` (data-model.md `Step`) or `Error`;
  - when the patch fails, add research R5's reverse probe, which sets the already-applied help;
  - replace bodge's `commit` with data-model.md "Apply lifecycle" step 4 (all temp files, then
    renames; FR-006);
  - write tests for every apply error row in contracts/cli.md, permissions kept, file creation
    with folders, and all-or-nothing across two files (SC-002), including a temp write failing
    for the second file.
- [X] T012 [P] [US2] Write `src/patch/select.rs`, following research R4:
  - `blocks(text) -> Vec<ChangeBlock>` (data-model.md `ChangeBlock.old_start`, `.removed`,
    `.added`, `.note`), with the
    note matching taken from `notes.rs`;
  - `reduce(text, accepted: &[bool]) -> Option<String>`, which recomputes the hunk counts and
    returns `None` when nothing was accepted.
  - Tests: accept 1 and 3 of three, then `apply` the result (SC-005); a hunk with every block
    declined is dropped; `-R` together with selection.
- [X] T013 [US2] In `src/patch/mod.rs`, write a `Prompt` trait (`is_terminal`, `ask(shown) ->
  Answer {Yes, No, Quit}`) and `apply_interactive(text, &ApplyOptions, &mut dyn Prompt)`:
  - show each block as contracts/cli.md shows it;
  - after `q`, decline the rest;
  - return `no changes accepted` when nothing was accepted.
  - Tests use a scripted prompt, and also cover the not-a-terminal error.
- [X] T014 [US2] Add `Apply` to `src/main.rs`:
  - `-p`, `--check`/`--dry-run`, `-R`, `-C` and `-i`;
  - the error for `-i` with `-`;
  - a terminal `Prompt` that asks on stderr and reads stdin;
  - print the steps (`describe`, from bodge).
  - In `tests/cli.rs`, add exit-code tests: 0, 1, and 2 for `-p x`.

---

## Phase 5: User Story 3 - Review points to the new commands (P3)

**Goal**: `review` checks its patch with copyholder's apply and prints `view`/`apply` commands.

**Independent Test**: in `tests/cli.rs`, `sample_then_review_writes_a_patch_that_applies` runs
the printed `apply:` command and the document changes.

- [X] T015 [US3] In `src/review/patch.rs`, replace `require_git`/`git_check` with an in-memory
  `patch::apply` check (research R6). Remove `Error::GitMissing` and its uses in
  `src/review/mod.rs`, and update `PatchCheck` and its tests.
- [X] T016 [US3] Change `report()` in `src/review/patch.rs` to print the three-line ending in
  contracts/cli.md "Changes to `review`", including `-C <dir>` (research R7). Update the report
  tests and `tests/cli.rs` to run the printed command.

---

## Phase 6: Polish

- [X] T017 [P] README: add a "View and apply" section that points to bodge's option meanings and
  this feature's contract, and change Review's apply instructions. Mark what Feature 4 replaces
  (research R6, R7) in `specs/003-review-patch/`: `contracts/cli.md` ("Output" last line, "git
  missing"), `spec.md` (the "`git` not installed" edge case, the `git apply --check` requirement,
  SC-001 now "passes `copyholder apply --check`") and `plan.md` (Primary Dependencies, the
  `patch.rs` comment).
- [X] T018 Run quickstart.md's manual steps in the scratchpad.
- [X] T019 Run the gates: `CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets --all-features`
  and `cargo test --all-targets --all-features`. Check `cargo llvm-cov` doesn't lower overall
  coverage.

---

## Dependencies

- Setup comes first, then Foundational: T002 and T003 run in parallel, and T004 follows T003.
- US1 (T005–T010) needs Foundational. T008 needs T005–T007, then T009 and T010 follow.
- US2: T011 needs T002 only. T012 needs T007 and T011. T013 needs T008 and T012, then T014.
- US3 needs T011. It doesn't need US1's `view` code, only the printed command text.
- Polish comes last.

## Parallel Examples

- Foundational: T002 (error.rs) with T003 (diff.rs).
- US1: T005, T006 and T007 can run at the same time. T011 (US2) can also start alongside them.
- After T011: T012 alongside T015.

## Implementation Strategy

1. **MVP**: Setup, Foundational and US1. That gives a usable `view` for the patches `review`
   already writes.
2. US2 adds `apply`, then `-i`.
3. US3 switches `review` over. After it, `review` no longer needs git.
4. Polish, then the gates.
