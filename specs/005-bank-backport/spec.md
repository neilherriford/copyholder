# Feature Specification: Backport a Tailored Document into the Bank

**Feature Branch**: `005-bank-backport`

**Created**: 2026-12-14

**Status**: Draft

**Input**: User description: "backport a tailored document into the bank as a patch" (full text
in the `/speckit-specify` request).

`copyholder bank <document>` is `review` (Feature 3) turned around. `review` takes the bank and
suggests changes to a document. `bank` takes a tailored document and suggests changes to the
bank. Config, consent, the checks, and the patch's notes and file naming all work as in Feature 3.
Its patch is viewed and applied with Feature 4's commands.

## Clarifications

### Session 2026-12-14

- Q: Is a document line whose name or number is in the job description but not the bank
  banked? → A: No, it's dropped ("only in the job description"). To bank it, add the fact to
  `work-history.markdown` first.
- Q: Is a number or name that only your document has (not the bank, not the job description)
  banked? → A: Yes, as usual; the document is enough of a source.
- Q: Are case, spacing and punctuation ignored when deciding a line is already in the bank? →
  A: Yes; only a change in the words makes a candidate.
- Q: May a rewrite drop a number or name the replaced bank item had? → A: Yes; the rewrite
  replaces the item as written.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A bank patch, never a changed file (Priority: P1)

After tailoring `resume.markdown` for an application, the developer runs
`copyholder bank resume.markdown` and gets `resume.bank.patch` beside it.

**Why this priority**: the bank is the source of truth, and nothing may change it unseen.

**Independent Test**: Run it on a document with one new bullet. The document and every bank
file are unchanged byte for byte, and the patch applies cleanly from the workspace root.

**Acceptance Scenarios**:

1. **Given** a document with wording the bank lacks, **When** `bank` runs, **Then** it writes
   `<name>.bank.patch` next to the document. Its paths are relative to the workspace root
   (`bank/bullets.markdown`). It prints the observations and the `view` and `apply` commands,
   with `apply -C <workspace>`.
2. **Given** any run, **Then** the document and every bank file are unchanged byte for byte.

---

### User Story 2 - Only new wording (Priority: P2)

**Independent Test**: A document copied straight from the bank resume produces no patch, and the
model isn't called.

**Acceptance Scenarios**:

1. **Given** a line that appears word for word in some bank file, ignoring case, spacing and
   punctuation, **Then** it isn't a candidate and is never sent.
2. **Given** blank lines, headings, front matter and list markers, **Then** they aren't
   candidates. Only the text of a line counts.

---

### User Story 3 - Rewrites replace (Priority: P3)

**Independent Test**: A document whose bullet is a reworded bank bullet gives a patch that
replaces that bullet in place. The old wording is gone and no second copy is added.

**Acceptance Scenarios**:

1. **Given** the model marks a candidate as a rewrite of a bank item, **Then** the change
   replaces that item where it is, as written, even if it leaves out a number or name the old
   item had.
2. **Given** the model marks a candidate as new but it closely matches an existing item in the
   target file, **Then** the change is dropped as a near-duplicate, naming the item.

---

### User Story 4 - Right file, right heading (Priority: P4)

**Independent Test**: A profile line lands in `profiles.markdown`. A bullet lands under its
job's heading in `bullets.markdown`.

**Acceptance Scenarios**:

1. **Given** a new bullet for a job that has a heading in `bullets.markdown`, **Then** it is
   added under that heading.
2. **Given** no heading matches the job, **Then** the change adds one, named as in
   `work-history.markdown`, and the patch note says so.
3. **Given** any addition, **Then** it never goes inside a NEVER USE section.

---

### User Story 5 - NEVER USE and invented facts are dropped (Priority: P5)

**Independent Test**: Seed the document with a NEVER USE item and a figure found nowhere else.
Neither reaches the patch, and both are reported as dropped with the reason.

**Acceptance Scenarios**:

1. **Given** an added line containing a NEVER USE item from any bank file, **Then** it is
   dropped, naming the item and its file.
2. **Given** an added line with a number or name that appears neither in the bank nor in the
   document line it quotes, **Then** it is dropped. One that the quoted document line has (and
   the job description doesn't) is banked like any other change.
3. **Given** a change whose quoted document line isn't in the document, **Then** it is dropped
   as unsourced.
4. **Given** an added line with a name or number that is in the job description but in no bank
   file (e.g. "Kafka"), **Then** it is dropped as `"Kafka" is only in the job description`, even
   though the document has it.

---

### User Story 6 - Nothing to bank (Priority: P6)

**Acceptance Scenarios**:

1. **Given** no candidates, or no change survives the checks, **Then** the last line says
   `nothing to bank` and no patch is written.

### Edge Cases

- **A document outside an application folder**: an error, as in `review`. The job description
  is needed for the checks.
- **A bank file missing**: changes for it create it. A file with no NEVER USE section gives a
  warning, as in `review`.
- **The same candidate fits two files**: only the first change for a candidate is kept; later
  ones are dropped as duplicates.
- **Front matter** (including `keywords`): never a candidate.
- **An earlier `.bank.patch`**: never overwritten. The new patch takes the next free name.
- **A truncated or malformed model answer, no network, rate limits, refusals**: as in `review`.
- **A rewrite whose quoted bank item isn't found exactly once** in the named file: dropped, as
  "doesn't match the bank".

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `copyholder bank <DOCUMENT> [--yes]` MUST write a unified diff of bank changes to
  `<stem>.bank.patch` next to the document, or the next free `<stem>.bank-N.patch`. The diff's
  paths are relative to the workspace root. Nothing else is written, apart from consent records.
- **FR-002**: Candidates MUST be found in code: each body line of the document whose words
  appear, in order, in no bank file. List markers, emphasis, case, spacing and punctuation are
  ignored, so only a change in the words makes a candidate. Only candidates and the bank files
  are sent to the model. The rest of the document is not sent.
- **FR-003**: For each candidate it wants banked, the model MUST give: the target file (one of
  bullets, profiles, letter-paragraphs, email-templates or work-history), the heading, whether
  it is new or a rewrite, the existing item's exact text for a rewrite, the line to add, and the
  quoted document line.
- **FR-004**: Code MUST check each change and drop it with a reason if:
  - its quoted document line isn't a candidate;
  - a rewrite's item isn't found exactly once;
  - a new item closely matches an existing item in the target file;
  - an added line contains a NEVER USE item;
  - an added line has a number or name in neither the bank nor its quoted document line;
  - an added line has a number or name in the job description but in no bank file;
  - it repeats an earlier change's candidate.
- **FR-005**: Additions MUST go under the named heading, before any NEVER USE section. A
  missing heading is added before the NEVER USE section.
- **FR-006**: The patch MUST start with notes, one per change: the target file, the heading,
  new or rewrite, and the quoted document line. It MUST apply cleanly to the bank from the
  workspace root before it is written; otherwise nothing is written.
- **FR-007**: stdout MUST show the observations, then the kept changes, then the dropped
  changes with reasons, then the result line (the `view`/`apply` commands, or `nothing to
  bank`). Errors and warnings go to stderr in copyholder's format.
- **FR-008**: The provider, model and consent MUST be `review`'s, with the same config and
  consent records. The consent preview lists what is sent: the candidates and the bank files.

### Key Entities

- **Candidate**: a document line, with its line number, that no bank file contains.
- **Bank change**: the target file, heading, new or rewrite (and the replaced item), the added
  line, the quoted candidate, and a verdict (kept, or dropped with a reason).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Across all scenarios, no bank file or document changes, byte for byte.
- **SC-002**: Every written patch passes `git apply --check` from the workspace root.
- **SC-003**: Across a test set of model answers seeded with NEVER USE items, no written patch
  adds a line containing one.
- **SC-004**: A document copied straight from the bank resume produces no patch and no request
  to the model.
- **SC-005**: In a rewrite test, the bank after applying the patch has exactly one version of
  the bullet: the new one.

## Assumptions

- The developer reviews the patch with `copyholder view` and applies it with
  `copyholder apply -C <workspace>`.
- "Closely matches" uses the same similarity measure `view` uses to pair lines. The threshold
  is a plan decision.
- `bank` checks its patch with copyholder's own apply, as `review` does since Feature 4.
  SC-002's `git apply --check` is checked in tests, not needed at run time.
- `questions-asked.markdown`, `questions-to-ask.markdown` and the bank `resume.markdown` are
  never targets. They do count when deciding what is already in the bank.
- Out of scope: applying the patch, committing, changing the document, fitting pages, banking
  interview answers, and deduplicating items already in the bank.
