# Feature Specification: View and Apply Review Patches

**Feature Branch**: `004-view-apply`

**Created**: 2026-12-13

**Status**: Draft

**Input**: User description: "I want to be able to visualize, and apply patches from the
commandline, in the same way that bodge does. See ~/development/bodge for details"

The behaviour follows the developer's own tool, bodge (its README, "view" and "apply").
Copyholder's version reads the patches `review` writes (Feature 3), including their notes.

## Clarifications

### Session 2026-12-13

- Q: Should `apply` let the developer accept or reject each change? → A: Whole patch by default,
  plus `apply -i`, which asks y/n for each change.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See what a patch changes, word by word (Priority: P1)

After `review`, a developer runs `copyholder view resume.review.patch`. Each removed line is shown
directly above the line that replaces it, with the words lined up so the changed words stand out.
The patch's notes (each change's source and reason) are shown first.

**Why this priority**: prose diffs are hard to read; a suggestion can't be judged until it can be
seen.

**Independent Test**: View a patch that rewords part of a long line; the old and new lines are
shown one above the other, and unchanged words line up in the same columns.

**Acceptance Scenarios**:

1. **Given** a review patch, **When** `view` runs, **Then** it prints the notes, then each changed
   region as removed lines paired with added lines, aligned by word, and changes nothing on disk.
2. **Given** output to a terminal, **When** `view` runs, **Then** removals and additions are
   colored, changed words are highlighted and unchanged text is dimmed; `--plain` or `NO_COLOR`
   turns color off.
3. **Given** `--context N`, **When** a changed line is long, **Then** unchanged text more than N
   characters from a change is replaced by `…` (N at least 5, default 15).
4. **Given** `--show-whitespace`, **Then** spaces and tabs inside changed text are shown as `·` and
   `→`. Stray tabs and trailing whitespace are always highlighted in color.
5. **Given** two files instead of a patch, **When** `view OLD NEW` runs, **Then** their
   differences are shown the same way. `-` reads a patch from standard input.

---

### User Story 2 - Apply a patch (Priority: P2)

Having read it, the developer runs `copyholder apply resume.review.patch` and the document is
updated.

**Why this priority**: applying is the step after viewing; it shouldn't need git or a repository.

**Independent Test**: Apply a review patch to its document; the document now equals the patched
text, and `--check` beforehand reports the same changes while writing nothing.

**Acceptance Scenarios**:

1. **Given** a patch whose changes all fit the document, **When** `apply` runs, **Then** the
   document is updated, keeping its permissions, and the files changed are listed.
2. **Given** the document was edited since the review so line numbers moved, **When** `apply`
   runs, **Then** each change is still placed by its surrounding text.
3. **Given** any change that no longer fits, **When** `apply` runs, **Then** nothing is written and
   the error names the file and the change that failed.
4. **Given** `--check` (or `--dry-run`), **Then** it reports what would change and writes nothing.
5. **Given** `-R`, **Then** an applied patch is undone.
6. **Given** `-p N` or `-C DIR`, **Then** paths are stripped and resolved as in bodge (default
   `-p 1`, so `a/resume.markdown` is `resume.markdown`).
7. **Given** `-i` on a terminal, **When** the developer accepts change blocks 1 and 3 of three, **Then**
   only those two are applied; declining all three writes nothing.

---

### User Story 3 - Review points to the new commands (Priority: P3)

`review`'s last line says how to view and apply what it wrote, with copyholder's own commands.

**Independent Test**: After a review, the printed commands, run as shown from the same folder,
view and apply the patch.

**Acceptance Scenarios**:

1. **Given** a written patch, **When** `review` finishes, **Then** its last lines show the
   `copyholder view` and `copyholder apply` commands for that patch, and they work as printed.

---

### Edge Cases

- **A patch with several files**: all are applied, or none.
- **A patch that creates a file** (`--- /dev/null`): the file and any missing folders are created.
- **An absolute path or `..` in a patch**: refused; nothing is written.
- **A binary patch, or text that isn't a patch**: an error; nothing is written.
- **Applying a patch twice**: the second run fails (the changes no longer fit) and writes nothing;
  the error suggests `-R` if the patch looks already applied.
- **No clipboard available** (not macOS, or `pbcopy` missing): the output is still printed; a note
  says it wasn't copied.
- **Output piped**: no color, unless `CLICOLOR_FORCE` is set.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `copyholder view <PATCH|->` MUST show a unified diff (including `review`'s patches
  and `git diff` output) with removed and added lines paired and aligned by word, as bodge does.
  `copyholder view OLD NEW` MUST show two files the same way.
- **FR-002**: For a `review` patch, `view` MUST show the notes before the diff.
- **FR-003**: `view` MUST support bodge's options with the same meaning: `--plain`,
  `--context [N]` (minimum 5, default 15), `--show-whitespace` and `--display-only`. Color is used
  only for a terminal, and `NO_COLOR` and `CLICOLOR_FORCE` are honoured.
- **FR-004**: `view` MUST also copy its output (without color) to the clipboard, unless
  `--display-only` is given. `view` never writes a file.
- **FR-005**: `copyholder apply [-p N] [--check|--dry-run] [-R|--reverse] [-C DIR] <PATCH|->` MUST
  apply a unified diff to the files it names. Hunks are placed by their context, so moved line
  numbers are tolerated.
- **FR-006**: `apply` MUST write nothing unless every change in every file applies. Each new text
  is first written to a temporary file beside its target, keeping the target's permissions; only
  when all are written are they renamed into place.
- **FR-007**: `apply` MUST refuse absolute paths and paths containing `..`, and binary patches.
- **FR-008**: `apply` MUST NOT need git or a repository.
- **FR-009**: Errors MUST use copyholder's error format (what happened, then how to fix it). Exit
  status is 0 on success, 1 when a patch can't be viewed or applied, 2 for a usage error.
- **FR-010**: `review` MUST end by printing the `view` and `apply` commands for the patch it wrote,
  in place of the `git apply` command (Feature 3, contracts/cli.md "Output").
- **FR-011**: `apply -i` (`--interactive`) MUST show each change block (a run of removed and
  added lines) in turn, as `view` shows it (with its note, for a review patch), and ask whether to
  apply it. One review change may span more than one block; each block shows that change's note. Only the accepted changes are
  applied, together: nothing is written unless every accepted change applies. Declining every
  change writes nothing. `-i` needs a terminal; without one it is an error. It can be combined
  with `--check`, which reports what the accepted changes would do.

### Key Entities

- **Patch**: a unified diff of one or more files, optionally preceded by notes.
- **Change block**: a run of removed lines and the added lines that replace them.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every patch `review` writes, `apply` produces exactly the text the patch
  describes, and `apply -R` restores the original byte for byte.
- **SC-002**: A patch that fails to apply leaves every file byte for byte unchanged.
- **SC-003**: In `view`'s output, every unchanged word on a paired line starts in the same column
  on the removed and the added line (for lines up to 200 characters).
- **SC-004**: On bodge's own sample patch, `copyholder view --plain` prints the same text as
  `bodge view --plain --display-only`.
- **SC-005**: With `-i`, a declined change block never appears in the written file, and an accepted one
  always does.

## Assumptions

- Copyholder includes this behaviour itself; the developer doesn't need bodge installed.
- The clipboard is macOS's `pbcopy`, as in bodge; elsewhere the copy is skipped with a note.
- Out of scope: the editor plugin (bodge's `docs/sublime-plugin-spec.md`), three-way merges, and
  editing a patch.
