# Research: Set Up a Workspace and Start an Application

Feature 1's stack and conventions apply ([001 plan](../001-render-markdown-pdf/plan.md)). Only new
decisions are listed.

## Folder names (FR-005)

- **Decision**: `deunicode` transliterates to ASCII, then our own code lowercases, keeps `a`–`z`
  and `0`–`9`, collapses every other run into one `-`, and trims `-` from both ends.
- **Rationale**: `deunicode` is deterministic, safe and table-driven. It folds `é` → `e` and
  `ß` → `ss`, and gives non-Latin names a readable form instead of an empty one.
- **Alternatives**: `unicode-normalization` with combining marks stripped (drops non-Latin
  scripts, so more names become empty); a slug crate (more rules than FR-005 asks for).

## Create-only writes (FR-001)

- **Decision**: folders are made one level at a time with `create_dir`, and an `AlreadyExists`
  result counts as skipped. Files are written to a temporary file in the target folder and
  moved into place with `tempfile`'s `persist_noclobber`, which fails rather than replace an
  existing file.
- **Rationale**: the "does it exist" check and the create happen as one operation, so even a file
  created between the check and the write is never overwritten. A failed write never leaves a
  half-written file.
- **Alternatives**: checking `exists()` before writing (a race); `OpenOptions::create_new` and
  then writing (a failure mid-write leaves a partial file).

## Workspace and git discovery

- **Decision**: the workspace is the nearest folder at or above the current one that contains
  `bank/`, falling back to the current folder. A git repository is detected by a `.git` folder or
  file in the workspace or any folder above it.
- **Rationale**: this mirrors Feature 1's `.copyholder/` lookup and needs no git dependency
  (FR-010: we never run git).
- **Alternatives**: `git2` or running `git rev-parse` (a heavy dependency or an external process,
  just to print a hint).

## Partial failures

- **Decision**: a failed create stops the command. The error carries the paths already created in
  that run, and `main` prints them before the error.
- **Rationale**: nothing is deleted (FR-001), so the developer needs to know what exists. A rerun
  fills in the rest (User Story 2).
