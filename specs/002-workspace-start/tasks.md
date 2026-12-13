# Tasks: Set Up a Workspace and Start an Application

**Input**: `specs/002-workspace-start/`, which holds plan.md, spec.md, research.md, data-model.md,
contracts/cli.md and quickstart.md.

**Tests**: Constitution Principle III applies to every task. Each task includes in-module
`#[cfg(test)]` unit tests against temporary folders (`tempfile::tempdir`). Those tests cover the
task's public functions and its error paths.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: the user story the task serves (US1–US4)

---

## Phase 1: Setup

- [X] T001 Add `deunicode` to `[dependencies]` in `Cargo.toml`, and add `pub mod workspace;` to
  `src/lib.rs` with an empty `src/workspace/mod.rs`

---

## Phase 2: Foundational (blocks every story)

- [X] T002 [P] Add error variants to `src/error.rs`, each with a `help()` worded as in
  contracts/cli.md (Errors):
  - `EmptyName { arg }`
  - `ReservedName { arg, name }`
  - `MissingBank { path }`
  - `Create { path, source, created: Vec<PathBuf> }`
- [X] T003 [P] Implement `slug(arg_name, value) -> Result<String, Error>` in
  `src/workspace/slug.rs`, following research.md (Folder names).
  - The output MUST satisfy the rule for data-model.md `Slug`.
  - Test at least 20 varied names for SC-005: spaces, punctuation, accents, `/`, `..`, mixed
    case, non-Latin text and `"!!!"`.
  - Check that the same input gives the same output.
- [X] T004 [P] Implement `Workspace::discover(cwd)` and `in_git` in `src/workspace/mod.rs`,
  following research.md (Workspace and git discovery) and data-model.md `Workspace.root` and
  `Workspace.in_git`.
- [X] T005 Implement `Report` (data-model.md `Report.created`, `Report.skipped`, `Report.next`) in
  `src/workspace/create.rs`, with:
  - `create_dir(report, path)`, which adds the path to `skipped` when it already exists;
  - `create_file(report, path, bytes)`, which writes a temporary file in the same folder and then
    calls `persist_noclobber`, so an existing file is skipped and left untouched (FR-001);
  - `Report::print`, which uses the format in contracts/cli.md.

  On a failed create, return `Error::Create` holding the paths created so far.

  Test that:
  - an existing file keeps its exact bytes;
  - a read-only folder gives `Error::Create` with the earlier paths in `created`.

**Checkpoint**: folder names, discovery and create-only writes all pass their unit tests.

---

## Phase 3: User Story 1 - Start an application (P1) 🎯 MVP

**Goal / Independent Test**: spec User Story 1.

- [X] T006 [US1] Implement `start(workspace, company, position) -> Result<Report, Error>` in
  `src/workspace/start.rs`.
  - Make both slugs (T003) and check them before touching anything.
  - Create `<company>/` and `<company>/<position>/`. Write `resume.markdown` with the bank
    resume's exact bytes, then empty `jd.markdown`, `about.markdown` and `coverletter.markdown`
    (FR-004).
  - Add the next steps from contracts/cli.md.
  - Test that the resume copy is byte-identical (SC-003), and that two positions at one company
    sit side by side.
- [X] T007 [US1] Add the `start <COMPANY> <POSITION>` subcommand to `src/main.rs`.
  - It calls `Workspace::discover` on the current folder, then `start`, then `Report::print`.
  - Errors use the existing error block. For `Error::Create`, print the `created` list first.

**Checkpoint**: quickstart step 4 passes, given a hand-made `bank/resume.markdown`.

---

## Phase 4: User Story 2 - Run it twice (P2)

**Goal / Independent Test**: spec User Story 2.

- [X] T008 [US2] In `src/workspace/start.rs`, add tests showing that a second `start` after the
  files have been edited:
  - leaves every file byte-identical;
  - lists every path as skipped (SC-001, SC-004).

  Also add tests for a folder missing only `about.markdown`, and for `"Acme, Inc."` followed by
  `acme inc` (edge cases). Fix `start` if any of these tests fail.

**Checkpoint**: quickstart step 5 passes.

---

## Phase 5: User Story 3 - Set up a new workspace (P3)

**Goal / Independent Test**: spec User Story 3.

- [X] T009 [US3] Implement `BANK` (data-model.md `BankFile.name` and `BankFile.title`) and
  `init(workspace) -> Result<Report, Error>` in `src/workspace/init.rs`.
  - Create `bank/` and the eight files with the content shown in contracts/cli.md (Bank file
    content). The resume is created empty (FR-003).
  - Add the next steps.
  - Test an empty folder, a rerun (everything skipped), and a bank with one file deleted and
    another edited: only the deleted one comes back, and the edited one is unchanged.
- [X] T010 [US3] Add the `init` subcommand to `src/main.rs`.

**Checkpoint**: quickstart steps 2 and 6 pass.

---

## Phase 6: User Story 4 - Missing bank (P4)

**Goal / Independent Test**: spec User Story 4.

- [X] T011 [US4] In `src/workspace/start.rs`, check before any create that `bank/resume.markdown`
  exists, and return `Error::MissingBank` if not (FR-007). Also return `Error::ReservedName` when
  the company slug is `bank` (FR-006). Test that an empty folder is still empty after each of
  these errors.

**Checkpoint**: quickstart steps 1 and 7 pass.

---

## Phase 7: Polish

- [X] T012 [P] In `tests/cli.rs`, add command-line tests for `init`, then `start`, then `start`
  again:
  - exit codes 0, 1 and 2;
  - the `created:`, `skipped` and `next:` sections;
  - `git init` among `init`'s next steps outside a repository, not inside one, and never in
    `start`'s (FR-010).
- [X] T013 [P] Add an "Applications" section to `README.md` covering `init` and `start`, the
  workspace layout and the folder-name rule. Link to the spec instead of repeating it.
- [X] T014 Run quickstart.md end to end in a scratch folder, check coverage with
  `cargo llvm-cov`, and pass both Definition of Done gates.

---

## Dependencies

- Setup (T001) comes first, then Foundational (T002–T005).
- US1 (T006–T007) needs Foundational.
- US2 (T008) and US4 (T011) extend `start.rs`, so they follow US1 and run one after the other
  (same file).
- US3 (T009–T010) needs only Foundational, so it can run alongside US1. T010 and T007 both edit
  `main.rs`, so do them one after the other.
- Polish comes last.

## Parallel Examples

- Foundational: T002, T003 and T004 touch different files. Start them together; T005 needs T002.
- After Foundational: T006 (start.rs) and T009 (init.rs) can run at the same time.
- Polish: T012 and T013 can run at the same time.

## Implementation Strategy

1. **MVP**: Setup, Foundational and US1. With a hand-made bank resume, `start` already produces
   working application folders.
2. Add US2, which locks in the no-overwrite guarantee.
3. Add US3 for `init`, then US4 for the missing-bank error.
4. Finish with Polish, then the Definition of Done gates.
