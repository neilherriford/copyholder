# Feature Specification: Set Up a Workspace and Start an Application

**Feature Branch**: `002-workspace-start`

**Created**: 2026-12-12

**Status**: Draft

**Input**: User description: "Feature 2: `copyholder init` creates a bank of reusable material;
`copyholder start <company> <position>` creates a folder for one application."

## Clarifications

### Session 2026-12-12

- Q: Where does `start` put an application folder? → A: `<company>/<position>/` in the
  workspace root, beside `bank/`.
- Q: What does `init` put in the bank resume? → A: Nothing; it is an empty file.
- Q: What happens outside a git repository? → A: Both commands work; `init` suggests `git init`
  (changed by the user: `start` no longer does).
- Q: Two spellings that give the same folder name? → A: The same application; existing files are
  skipped.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Start an application (Priority: P1)

In a workspace that has a bank, a developer runs `copyholder start "Acme Corp" "Staff Engineer"`
and gets a folder for that application, holding a copy of the bank resume and empty files for the
job description, notes about the company, and the cover letter.

**Why this priority**: Every application starts here; it is the command used most.

**Independent Test**: In a workspace with a bank resume, run `start`; the folder holds the four
files and its resume is byte-identical to the bank resume.

**Acceptance Scenarios**:

1. **Given** a bank resume, **When** the developer runs `start Acme "Staff Engineer"`, **Then**
   `acme/staff-engineer/` holds `resume.markdown` (identical to the bank resume) and
   empty `jd.markdown`, `about.markdown` and `coverletter.markdown`, and the output lists the four
   files and what to do next.
2. **Given** `acme/staff-engineer/` exists, **When** the developer runs
   `start Acme "Principal Engineer"`, **Then** `acme/principal-engineer/` is created
   beside it.

---

### User Story 2 - Run it twice (Priority: P2)

Running `start` again for the same application changes nothing and says so.

**Why this priority**: Developers edit these files by hand; losing that work would be the worst
failure this feature can have.

**Independent Test**: Start an application, edit its files, run the same `start` again; every file
is byte-identical to before, and the output lists each one as already existing.

**Acceptance Scenarios**:

1. **Given** a started application whose files have been edited, **When** `start` is run again
   with the same names, **Then** no file changes and every file is listed as skipped.
2. **Given** an application folder missing `about.markdown`, **When** `start` is run again,
   **Then** only `about.markdown` is created and the other files are listed as skipped.

---

### User Story 3 - Set up a new workspace (Priority: P3)

In an empty directory, `copyholder init` creates the bank. In an existing workspace it adds only
what is missing.

**Why this priority**: It runs once per workspace, but without it there is nothing to start from.

**Independent Test**: Run `init` in an empty directory, then `start`; an application folder
exists. Delete one bank file, edit another, and run `init` again; only the deleted file comes back
and the edited one is unchanged.

**Acceptance Scenarios**:

1. **Given** an empty directory, **When** the developer runs `init`, **Then** `bank/` holds the
   eight bank files (FR-002) and the output lists them and what to do next.
2. **Given** a workspace whose bank lacks `questions-asked.markdown`, **When** `init` runs,
   **Then** only that file is created and the rest are listed as skipped.

---

### User Story 4 - Missing bank (Priority: P4)

Running `start` where there is no bank resume explains the problem and creates nothing.

**Why this priority**: A clear message here is how a new user discovers `init`.

**Independent Test**: Run `start` in an empty directory; it exits with an error naming the missing
bank resume and suggesting `copyholder init`, and the directory is still empty.

**Acceptance Scenarios**:

1. **Given** no `bank/resume.markdown`, **When** `start Acme Engineer` runs, **Then** it exits
   with an error that names the missing file and tells the developer to run `copyholder init`,
   and no file or folder is created.

---

### Edge Cases

- **Not a git repository**: both commands work; `init` suggests `git init` as a next step.
- **Names that produce the same folder name** (`"Acme, Inc."` and `acme inc`): they are the same
  application; the second run skips the existing files and says the folder already existed.
- **Empty names**, or names with no letters or digits (`"!!!"`): an error naming the argument;
  nothing is created.
- **Path separators and dots** (`a/b`, `..`): treated like any other symbol, so the folder is
  always exactly two levels below the workspace and never escapes it.
- **A company named `bank`** (or anything that derives to `bank`): an error, since `bank/` is the
  bank; nothing is created.
- **A partly created folder** from an earlier failure: `start` or `init` fills in only the missing
  files (User Story 2, scenario 2).
- **No write permission**: an error naming the path that could not be written; files already
  created in that run are kept and listed.
- **Run from a subfolder** of a workspace: the workspace is the nearest folder at or above the
  current one that contains `bank/`.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `init` and `start` MUST NOT overwrite, edit, move or delete any existing file or
  folder. A file that exists is skipped, whatever its content.
- **FR-002**: `init` MUST create `bank/` in the current directory (unless a workspace is found per
  the edge cases) with: `resume.markdown`, `bullets.markdown`, `letter-paragraphs.markdown`,
  `profiles.markdown`, `email-templates.markdown`, `work-history.markdown`,
  `questions-to-ask.markdown` and `questions-asked.markdown`.
- **FR-003**: The bank resume MUST be created empty. Every other bank file MUST start with a title
  heading and an empty `NEVER USE` section.
- **FR-004**: `start <company> <position>` MUST create `<company>/<position>/` in the workspace with
  `resume.markdown` (a byte-for-byte copy of the bank resume) and empty `jd.markdown`,
  `about.markdown` and `coverletter.markdown`.
- **FR-005**: Folder names MUST be derived from the arguments by: transliterating to ASCII
  (`é` → `e`, `東京` → `dong-jing`), lowercasing, keeping ASCII letters and digits, turning every other run of
  characters into a single `-`, and trimming `-` from both ends. The same input MUST always give
  the same name.
- **FR-006**: A name that derives to empty, or a company that derives to `bank`, MUST be an error
  that names the argument; nothing is created.
- **FR-007**: If the bank resume is missing, `start` MUST fail before creating anything, naming the
  missing file and suggesting `copyholder init`.
- **FR-008**: Each command MUST print, in this order, the files and folders it created, those it
  skipped because they already existed, and what to do next. Paths are shown relative to the
  workspace.
- **FR-009**: Errors MUST follow the existing error format (what happened, then how to fix it) and
  exit with status 1; usage errors exit with status 2.
- **FR-010**: When the workspace is not inside a git repository, `init`'s next steps MUST include
  `git init`; `start`'s MUST NOT. Neither command runs git.
- **FR-011** (added with Feature 3): `init` MUST also create `.copyholder/config.toml`, the review
  config, if it doesn't exist. On a terminal it walks the developer through the provider and model
  (see the [Feature 3 contract](../003-review-patch/contracts/cli.md#setup-at-init)); without a
  terminal it writes a commented template. An existing config is skipped without asking.

### Key Entities

- **Workspace**: the folder containing `bank/` and one folder per company.
- **Bank**: reusable material; the resume is the source for every application's resume.
- **Application**: one company and position; its folder name comes from FR-005.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Across every acceptance scenario and edge case, no file that existed before a
  command runs differs, byte for byte, after it runs.
- **SC-002**: From an empty directory, a developer has a started application after exactly two
  commands (`init`, then `start`).
- **SC-003**: An application's resume is byte-identical to the bank resume at the time `start` ran.
- **SC-004**: Running either command a second time with the same arguments creates nothing and
  reports every file as skipped.
- **SC-005**: For 20 varied names (spaces, punctuation, accents, separators, mixed case), each
  derived folder name contains only `a`–`z`, `0`–`9` and single inner hyphens, and is identical
  on repeated runs.

## Assumptions

- Files use the `.markdown` extension; `resume.markdown` is recognised as a resume by Feature 1's
  file-name rule, so `copyholder render` works on it unchanged.
- Two different names that derive to the same folder are treated as the same application; the
  tool does not record the original names.
- Out of scope: LLM suggestions, patches, PDF rendering, interview prep, tracking application
  status, and committing to git.
