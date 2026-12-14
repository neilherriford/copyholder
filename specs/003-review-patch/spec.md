# Feature Specification: Review a Document and Suggest Changes as a Patch

**Feature Branch**: `003-review-patch`

**Created**: 2026-12-13

**Status**: Draft

**Input**: User description: "Feature 3: `copyholder review <document>` asks a language model for
job-specific changes and writes them as a patch; the document is never changed."

## Clarifications

### Session 2026-12-13

- Q: How often is consent asked? → A: Once per workspace and provider and model; again when either
  changes.
- Q: What if a patch from an earlier review exists? → A: Keep it; write the next free name.
- Q: Where does the API key come from? → A: An environment variable named in the config.
- Q: Is `about.markdown` sent? → A: Yes, when it isn't empty; it is also an allowed source.
- Q: What happens to an added number or date found in no source? → A: The change is dropped and
  reported.

### Session 2026-12-13 (after plan review)

- Q: What happens to a change with no source, or a quote not found in its source? → A: Always
  dropped and reported (was: flagged).
- Q: Does the document's own text count as a source? → A: Yes.
- Q: Is a change dropped when it adds a capitalised name found in no source? → A: Yes.
- Q: Can the job description or company notes back a figure or name in an added line? → A: No.
  Figures and names must appear in the bank or the document; words in the application's folder
  names (company, position) also pass.
- Added by the user: a fake sample workspace, created by `copyholder sample <dir>`, as the
  baseline for comparing reviews (User Story 7). The content is realistic but fake.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Get a patch, never a changed file (Priority: P1)

In an application folder (Feature 2), a developer runs `copyholder review resume.markdown`. The
tool reads the bank and `jd.markdown`, asks the configured model for changes that fit the job,
prints its observations and recommended actions, and writes a patch next to the document.

**Why this priority**: The patch is the product; every other story constrains what is in it.

**Independent Test**: With a stand-in model that returns a fixed answer, run `review`; the
document is byte-identical afterwards and the patch applies cleanly to it.

**Acceptance Scenarios**:

1. **Given** an application with a resume and a job description, **When** `review` runs and the
   model suggests changes, **Then** `resume.review.patch` is written beside the resume, it applies
   cleanly, the resume is unchanged, and observations and actions are printed.
2. **Given** a model answer whose changes would not apply cleanly, **When** `review` runs,
   **Then** no patch is written and the developer is told why.

---

### User Story 2 - The bank comes first (Priority: P2)

When a bank bullet already says what the job asks for, the patch uses that bullet instead of new
wording.

**Why this priority**: The bank holds the developer's own vetted phrasing; new wording is a
fallback.

**Independent Test**: With a bank bullet that matches a job requirement, the patch adds that
bullet verbatim and cites it as the source.

**Acceptance Scenarios**:

1. **Given** a bank bullet matching a requirement in the job description, **When** a change
   addresses that requirement, **Then** the added line is the bank bullet, cited by file and line.

---

### User Story 3 - NEVER USE is enforced (Priority: P3)

Nothing the developer has listed under a NEVER USE heading appears in an added line.

**Why this priority**: These are things the developer has decided never to claim; one slip can
cost an application.

**Independent Test**: With a stand-in model that proposes a line containing a NEVER USE item, that
change is missing from the patch and the output names it as dropped.

**Acceptance Scenarios**:

1. **Given** `Kubernetes` under NEVER USE in any bank file, **When** the model proposes a line
   mentioning `kubernetes`, **Then** that change is dropped and the developer is told which item
   it contained.

---

### User Story 4 - Unsourced claims are dropped (Priority: P4)

Every change names its source. A change with no source, or that adds a figure or name found in no
source, is dropped and reported.

**Why this priority**: Fabricated claims on a resume are worse than none.

**Independent Test**: A stand-in model answer with one sourced and one unsourced change produces a
patch with only the sourced one, and the output lists the other as dropped.

**Acceptance Scenarios**:

1. **Given** a change that cites a source, **When** the quoted text is not found in that source,
   **Then** the change is dropped as unsourced.
2. **Given** a change that adds a number or date found in none of the sources, **When** `review`
   runs, **Then** that change is dropped and the developer is told.
3. **Given** a change that adds `Kafka` or `Staff Engineer` found in neither the bank nor the
   document (even if the job description has it), **When** `review` runs, **Then** that change
   is dropped, naming the word.
4. **Given** a figure already in the document, **When** a change moves it to another line,
   **Then** the change is kept.

---

### User Story 5 - Consent (Priority: P5)

Before anything is sent, the developer sees what will be sent and to whom, and agrees.

**Why this priority**: Resumes are personal data; sending them is the developer's decision.

**Independent Test**: Run `review` and decline; no request is made, nothing is written.

**Acceptance Scenarios**:

1. **Given** no consent recorded for this workspace, provider and model, **When** `review` runs, **Then** it lists the files to be sent,
   their size, and the provider and model, and waits for a yes.
2. **Given** the developer declines, or there is no terminal to ask on, **Then** nothing is sent,
   nothing is written, and the exit is an error that says how to consent.
3. **Given** consent recorded for Ollama, **When** the config switches to Claude, **Then** the
   preview and question appear again.

---

### User Story 6 - Nothing to suggest (Priority: P6)

When the model has no changes, the tool says so and writes no patch.

**Independent Test**: A stand-in model answer with observations but no changes prints them and
writes no file.

**Acceptance Scenarios**:

1. **Given** a model answer with no changes (or none left after the checks), **When** `review`
   runs, **Then** it prints "no changes to suggest", writes no patch, and exits successfully.

---

### User Story 7 - A fake baseline to compare reviews against (Priority: P7)

`copyholder sample <dir>` creates a complete fake workspace: a filled-in bank and one application
with a resume, a job description and company notes. It also writes `EXPECTED.markdown`, which
lists what a good review of that application should and shouldn't do. Reviews from different
models, prompts or versions can then be compared on the same inputs.

**Why this priority**: Without fixed inputs, reviews can't be compared, and the checks can't be
shown working on a realistic case.

**Independent Test**: Run `sample` in two empty folders; every file is byte-identical. Running it
again over an existing sample creates nothing.

**Acceptance Scenarios**:

1. **Given** an empty folder, **When** `copyholder sample .` runs, **Then** it creates `bank/`,
   one application folder and `EXPECTED.markdown`, and the next steps say to run `review` on the
   sample resume.
2. **Given** the sample, **When** it is reviewed, **Then** it contains at least one trap for each
   check: a bank bullet matching the job, a NEVER USE item the job asks for, a figure only in the
   bank, and a skill the job wants that no source supports.

---

### Edge Cases

- **Missing or empty `jd.markdown`**: an error asking for the job description; nothing is sent.
- **Missing bank**: an error suggesting `copyholder init`; nothing is sent.
- **A bank file without a NEVER USE section**: treated as having no items; a warning names it.
  The bank resume is exempt.
- **No network, rate limit, provider error**: an error saying what happened and what to try;
  nothing is written. A rate limit is retried a few times before failing.
- **A truncated or malformed model answer**: asked again once; if still unusable, an error;
  nothing is written.
- **Too much to send** for the provider's limit: an error before sending, naming the size. If a
  local model reports it read less than was sent, the answer is discarded with an error.
- **No config yet**: an error whose help shows an example config.
- **Not a git repository**: works the same; the patch check does not need a repository.
- **A patch from an earlier review already present**: it is never overwritten; the new patch gets
  the next free name (`resume.review-2.patch`, …).
- **`git` not installed**: no longer matters; replaced by Feature 4 (research R6), which checks
  with copyholder's own `apply`.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `review` MUST NOT modify the document or any other existing file. It creates only
  the patch file and, if needed, its consent record.
- **FR-002**: The input sent MUST be: the document, every bank file (including work history), the
  application's `jd.markdown`, and its `about.markdown` when not empty. The workspace and
  application are found as in Feature 2.
- **FR-003**: The provider and model MUST be chosen in a config file, found like templates
  (nearest `.copyholder/`, then the user config folder). Supported providers: Anthropic (Claude)
  and a local Ollama server.
- **FR-004**: The API key MUST be read from an environment variable whose name the config gives
  (e.g. `api_key_env = "ANTHROPIC_API_KEY"`); a key written in a config file is an error. The key
  MUST never appear in output, errors or files. A local Ollama server needs no key.
- **FR-005**: Every change MUST name its source (bank file and line, work history, job description,
  company notes, or the document) and quote the text it relies on. A quote not found verbatim in that source, or a
  change with no source, MUST be dropped and reported.
- **FR-006**: A change whose added lines contain a number or date, or a capitalised name (other
  than at the start of a sentence), found in neither the bank nor the document MUST be dropped and
  reported. The job description and company notes don't count here; words in the application's
  folder names do.
- **FR-007**: A change whose added lines contain any NEVER USE item MUST be dropped and reported.
  NEVER USE items are the list items under a `NEVER USE` heading in any bank file; matching ignores
  case and requires whole words.
- **FR-008**: The model MUST be instructed to prefer bank items over new wording; a change that
  adds a bank item MUST add it verbatim.
- **FR-009**: The patch MUST be a unified diff against the document, MUST pass
  `copyholder apply --check` (was `git apply --check`; changed by Feature 4), and MUST start with notes listing each change's source and any flag
  (a bank item added with different wording is flagged). A patch that fails the check is not
  written.
- **FR-010**: Observations and recommended actions MUST print on standard output; dropped and
  flagged changes are listed with reasons.
- **FR-011**: Before the first request, the tool MUST show the files to be sent, their total size,
  and the provider and model, and proceed only on an explicit yes.
  Consent is remembered per workspace and provider and model, in the user's own data folder (not
  the workspace), and asked again when the provider or model changes.
- **FR-012**: Errors MUST follow the existing error format and exit status 1.
- **FR-013**: `copyholder sample <dir>` MUST create the sample workspace with the same create-only
  rules as Feature 2 (FR-001 there). Its content MUST be fixed (identical on every run) and
  realistic but fake: a made-up person, companies and contacts in the style of the other samples
  (`Foo Bar`, `first.last@example.com`, `212-555-1212`, dates from 1970).
- **FR-014**: `EXPECTED.markdown` MUST list each trap in the sample and the outcome a correct
  review produces for it.

### Key Entities

- **Change**: an edit to the document with its replacement text, its source and quote, and any
  flag.
- **Review**: observations, recommended actions, and the changes that survive the checks.
- **Provider config**: provider, model, and where the key comes from.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every patch written passes `copyholder apply --check` against its document
  (Feature 4; was `git apply --check`).
- **SC-002**: Across all scenarios, no document or other existing file changes, byte for byte.
- **SC-003**: Across a test set of model answers seeded with NEVER USE items, no written patch has
  an added line containing one.
- **SC-004**: With consent declined or absent, the provider receives zero requests.
- **SC-005**: Across a test set seeded with unsourced claims, invented numbers and invented names,
  none appears in a written patch.
- **SC-006**: `sample` produces byte-identical files on every run, and every trap listed in
  `EXPECTED.markdown` exists in the sample files.

## Assumptions

- The document is any markdown file in an application folder: a resume or a cover letter.
- The patch is named `<document stem>.review.patch`, or `<stem>.review-N.patch` with the lowest
  free N when earlier ones exist.
- Tests use a stand-in model that returns fixed answers; no test needs a network or a key.
- Out of scope: applying patches, PDF rendering, page-limit fitting, interview prep, banking new
  phrases, and the editor plugin.
