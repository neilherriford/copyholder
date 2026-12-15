# Feature Specification: Fit a Document to Its Page Limit

**Feature Branch**: `006-fit-page-limit`

**Created**: 2026-12-14

**Status**: Draft

**Input**: User description: "fit a document to its page limit and suggest the cuts as a patch"
(full text in the `/speckit-specify` request).

`copyholder fit <document>` measures what `render` (Feature 1) would lay out, asks `review`'s
model (Feature 3) for cuts, and checks each cut by laying the document out again. Config,
consent, the NEVER USE check and the patch's file naming all work as in Feature 3. The patch is
viewed and applied with Feature 4's commands.

## Clarifications

### Session 2026-12-14

- Q: May a cut bring in a word that wasn't in the line when it applies a bank shortening
  pattern? → A: Yes, only where the change replaces that pattern's long wording with its short
  wording. Any other new word is still dropped.
- Q: May `fit` delete a whole bullet or paragraph? → A: Never; it only shortens wording inside
  lines. Removing a bullet is the developer's call.
- Q: Are cuts that save a line only together kept? → A: Yes. After the cuts are tested alone,
  the round tries the remaining cuts together and keeps them as a group if the group saves a
  line.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A patch that fits, never a changed file (Priority: P1)

**Why this priority**: `render` stops at "over the page limit by N lines" and leaves the
developer to guess what to cut.

**Independent Test**: Run `fit` on a resume 3 lines over its 2-page limit. The document is
unchanged byte for byte, and rendering the patched copy gives no page-limit error.

**Acceptance Scenarios**:

1. **Given** a document over its limit, **When** `fit` runs, **Then** it writes
   `<name>.fit.patch` next to the document and prints the lines over before and after, with the
   `view` and `apply` commands.
2. **Given** any run, **Then** the document is unchanged byte for byte.

---

### User Story 2 - Measured, not guessed (Priority: P2)

**Independent Test**: For a document `render` reports as N lines over, `fit` reports the same N
before any change.

**Acceptance Scenarios**:

1. **Given** a document, **Then** the report lists lines over the limit, each short last line
   (document line and its last words), and each broken placement rule. All are taken from the
   same layout `render` uses.
2. **Given** a short last line, **Then** it holds one or two words, and the paragraph or bullet
   it ends is a candidate.

---

### User Story 3 - Every saved line is checked (Priority: P3)

**Independent Test**: A cut that removes words but saves no line isn't in the patch. Neither is
a cut that leaves a new short last line.

**Acceptance Scenarios**:

1. **Given** a cut, **When** the copy with it is laid out again, **Then** the cut is kept only
   if the document gets shorter by at least one line, or loses a short last line. It is dropped
   if it creates a short last line or breaks a placement rule.
2. **Given** cuts that saved nothing alone, **When** the round lays them out together, **Then**
   they are kept as a group if together they save a line, and create no short last line or
   broken rule. Otherwise each is dropped as "saves no line".
3. **Given** several rounds, **Then** each round starts from the copy with the kept cuts, and
   the rounds stop when the document fits or after the last round.

---

### User Story 4 - Placement rules hold (Priority: P4)

**Independent Test**: With a keep-on-page rule for the first job, the patched document's first
job ends on page 1.

**Acceptance Scenarios**:

1. **Given** a template rule that a heading's section must end on page N, **When** it doesn't,
   **Then** that is reported as a problem to fix. No kept cut may break it.
2. **Given** a rule whose heading isn't in the document, **Then** a warning names it and the
   rule is skipped.
3. **Given** a section too long to ever end on its page, **Then** it is reported as a problem
   cuts can't fix, and the run continues with the other problems.

---

### User Story 5 - Cuts only (Priority: P5)

**Independent Test**: An answer whose change adds a word missing from the line it replaces, or a
NEVER USE item, has that change dropped and reported.

**Acceptance Scenarios**:

1. **Given** a change, **Then** every word of its new text must appear in the lines it
   replaces. The exception is a shortening pattern's short wording, used where the replaced text
   has that pattern's long wording.
2. **Given** a change that deletes a whole bullet or paragraph (its replacement leaves no
   words), **Then** it is dropped as "removes a whole item".
3. **Given** a change touching front matter, a table or the header block, **Then** it is
   dropped.

---

### User Story 6 - Already fits (Priority: P6)

**Acceptance Scenarios**:

1. **Given** a document within its limit, with no short last lines and no broken rules,
   **Then** `fit` prints `already fits`, sends nothing and writes no patch.

---

### User Story 7 - Can't fit (Priority: P7)

**Acceptance Scenarios**:

1. **Given** the rounds run out still over the limit, **Then** `fit` writes the cuts that
   helped, if any, and reports how many lines are still over. It exits with an error saying so.

### Edge Cases

- **No page limit in the template**: only short last lines and placement rules count. With none
  of those, `already fits`.
- **A cut that fixes one short last line but creates another**: dropped (US3).
- **A heading alone at the bottom of a page**: reported as a problem. A cut above it that pulls
  its section onto the same page counts as helping.
- **Tables and the header block**: never candidates, and changes to them are dropped.
- **An earlier `.fit.patch`**: never overwritten. The new patch takes the next free name.
- **A truncated or malformed answer, no network, rate limits, refusals**: as in `review`.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `copyholder fit <DOCUMENT> [--yes]` MUST write the kept cuts as a unified diff to
  `<stem>.fit.patch`, or the next free `<stem>.fit-N.patch`, next to the document. Nothing else
  is written, apart from consent records.
- **FR-002**: Problems MUST be measured from the same layout `render` produces, for the same
  document and template:
  - lines over the page limit;
  - short last lines, meaning the last line of a paragraph or bullet holds one or two words;
  - broken placement rules;
  - headings alone at the bottom of a page.
- **FR-003**: Templates MUST accept a keep-on-page rule: a heading's text and the page its
  section must end on. Existing templates without it keep working.
- **FR-004**: Shortening patterns MUST be read from a `Shortening patterns` section in any bank
  file: a table of long wording, short wording and lines saved. They are sent with the
  instructions. With none, only the built-in instructions are sent.
- **FR-005**: The model MUST receive the document, the measured problems and candidates, and the
  shortening patterns. It returns changes as find and replace, as in `review`.
- **FR-006**: Code MUST drop a change, with a reason, if:
  - its find text doesn't match the document exactly once;
  - it overlaps another change;
  - it touches front matter, a table or the header block;
  - its new text has a word not in the text it replaces, other than a shortening pattern's short
    wording applied where the replaced text has its long wording;
  - it deletes a whole bullet or paragraph (no words left);
  - it adds a NEVER USE item;
  - laid out again, alone or with the round's other leftover cuts, it saves no line and fixes no
    short last line;
  - it creates a short last line or breaks a placement rule.
- **FR-007**: `fit` MUST run at most a fixed number of rounds (default 3), each sending the
  current copy with its remaining problems. A run where nothing is wrong sends nothing.
- **FR-008**: The report on stdout MUST give the lines over before and after, short last lines
  before and after, the kept and dropped changes with reasons, any problems left, and the
  `view`/`apply` commands. If the document still doesn't fit, `fit` exits 1 after writing the
  patch.
- **FR-009**: The patch MUST start with notes (one per kept change, with the lines it saved). It
  MUST apply cleanly to the document before it is written.
- **FR-010**: Config, provider and consent MUST be `review`'s.

### Key Entities

- **Problem**: overflow (lines over), a short last line (document line and words), a broken
  keep-on-page rule (heading and page), or a heading alone at the bottom of a page.
- **Shortening pattern**: long wording, short wording, lines saved, and the file it came from.
- **Cut**: a change with its verdict and, when kept, the lines it saved.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Across all scenarios, no document changes, byte for byte.
- **SC-002**: Every written patch passes `git apply --check` against its document.
- **SC-003**: For every patch that claims a fit, rendering the patched document gives no
  page-limit error.
- **SC-004**: In every kept change, each word of the new text appears in the text it replaces,
  or comes from a shortening pattern whose long wording the replaced text has.
- **SC-005**: Before any change, `fit`'s lines-over count equals what `render` reports for the
  same document.

## Assumptions

- "Word" in SC-004 is compared ignoring case and punctuation. Numbers count as words.
- "Already fits" means no problem of any kind, not only being within the page limit.
- The round limit is a fixed default (3). Making it a setting is out of scope.
- `fit` checks its patch with copyholder's own apply, as `review` does. SC-002's
  `git apply --check` runs in tests.
- Out of scope: changing the template, fonts, sizes or margins; reordering sections; banking new
  shortening patterns; rewriting for the job description.
