# Research: View and Apply Review Patches

## R1. Port bodge's code into copyholder

- **Decision**: copy bodge's `align`, `diff`, `patch` (renamed `convert`), `render` and `apply`
  modules, with their tests, into `src/patch/`. Adapt them to copyholder: `Error` in place of
  `String`, pedantic Clippy, no `expect`, and no clap types outside `main.rs`. Also add bodge's
  crates `diffy` 0.5 (parsing and placing hunks) and `colored` 3.
- **Rationale**: bodge is the developer's own MIT project. It is a binary with no library target,
  so it can't be a dependency. SC-004 needs byte-identical output, which only the same algorithm
  gives. `diff.rs` is a SequenceMatcher port; `similar` pairs lines differently.
- **Alternatives**: a library crate split out of bodge (changes another repository, out of scope);
  reimplementing on `similar` (fails SC-004).

## R2. Hunk placement

- **Decision**: `diffy::apply`. It searches outward from the stated line for the hunk's exact
  context, as GNU patch does without fuzz.
- **Rationale**: it meets FR-005 (moved line numbers) and never silently places a hunk on
  different text.

## R3. Notes in `view`

- **Decision**: if the first line starts with `copyholder review of `, every line before the first
  `--- ` is notes. `view` prints them unchanged, then a blank line, then bodge's output. Parsing
  ignores the notes: diffy skips a preamble in unidiff mode, and bodge's converter skips lines
  that aren't headers.

## R4. What `-i` asks about

- **Decision**: one question per change block, meaning a run of `-` and `+` lines inside a hunk.
  For a declined block, its `-` lines become context and its `+` lines are dropped. The hunk
  counts are then recomputed and the reduced patch text goes through the same `apply` as the
  whole patch. A hunk with no accepted blocks is left out.
- **Note shown with a block**: the note numbered `N. line L` with the largest `L` that is ≤ the
  block's first old line. A review change only alters lines inside its `find`, so the block never
  starts before the note's line. A block with no such note gets none.
- **Rationale**: this matches `git add -p`'s split. It needs no new apply path, so all-or-nothing
  and permissions behave exactly as without `-i`.
- **Answers**: `y`, `n`, `q` (decline the rest), read through a `Prompt` trait so tests can script
  them. `-i` with the patch on stdin is an error because stdin is needed for the answers.

## R5. Already applied

- **Decision**: when the patch fails, try the reverse in memory. If the reverse applies cleanly,
  the error's help says the patch looks already applied, so `-R` undoes it.

## R6. Review checks with copyholder's own apply

- **Decision**: `review` checks its patch with `patch::apply` in check mode on the document's text,
  in place of `git apply --check`. This removes `Error::GitMissing` and `require_git`, and
  `PatchCheck` now carries the apply error.
- **Rationale**: FR-010 prints `copyholder apply`, so the check must be the same code. It also
  drops the git requirement (FR-008).

## R7. Review's last line

- **Decision**: `wrote resume.review.patch (2 changes)` followed by two lines, `view: copyholder
  view <P>` and `apply: copyholder apply <P>`. `<P>` is the patch path as given relative to the
  current folder. When the document isn't in the current folder, apply gets `-C <dir>`, because
  the patch names the bare file (`a/resume.markdown`). Example: `copyholder apply -C qux/eng
  qux/eng/resume.review.patch`.

## R8. Clipboard and color

- **Decision**: as bodge: `pbcopy` through a `Clipboard` trait (faked in tests). Color comes
  from `colored`'s `SHOULD_COLORIZE`, which honours `NO_COLOR` and `CLICOLOR_FORCE`, and is used
  only when stdout is a terminal or `CLICOLOR_FORCE` is set.
