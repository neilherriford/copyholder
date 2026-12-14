# Command Contract: `view` and `apply`

Options mean what they mean in bodge's README. Only the differences from bodge are listed here.

## `copyholder view [--display-only] [--plain] [--context [N]] [--show-whitespace] <PATCH|-> | <OLD> <NEW>`

- Output for a `review` patch: the notes as written, then a blank line, then bodge's output
  ([research R3](../research.md)).
- After printing, a note goes to stderr: `(copied to clipboard)`, or `(pbcopy unavailable; not
  copied)`.

## `copyholder apply [-p N] [--check|--dry-run] [-R|--reverse] [-C DIR] [-i|--interactive] <PATCH|->`

stdout gets one line per file, e.g. `patched resume.markdown`. With `--check`, the line reads
`would patch resume.markdown`.

`-i` shows each change block, then asks on stderr:

```text
change 1 of 3 in resume.markdown
1. line 14, source bullets.markdown:7. Reason: names the bank's latency figure

@@ -14,1 +14,1 @@
- Led the payments API rewrite.
+ Led the idempotent payments API rewrite, cutting p99 latency 38%.
apply this change? [y,n,q]
```

The changes are numbered in order. `q` declines this change and every change after it. If no
change was accepted, stdout gets `no changes accepted` and nothing is written.

## Errors (stderr, exit 1)

Every error is followed by a `help:` line.

| Case | Message | help |
|------|---------|------|
| can't read the patch | `can't read <path>: <reason>` | check the path |
| no file entries | `<path> isn't a patch: <reason>` | pass a unified diff, e.g. from `review` or `git diff` |
| binary entry | `<file>: binary patches aren't supported` | apply it with git |
| `-R` of a copy | `<file>: reversing a copy isn't supported` | delete the copy instead |
| unsafe path | `<file>: unsafe path in patch` | paths must be relative, without `..` |
| a hunk doesn't fit | `<file>: change at line <n> doesn't match the file` | the file changed since the patch was made; re-run `review`. If the patch looks already applied: `it looks already applied; undo with -R` |
| missing file | `<file>: no such file` | check `-C` and `-p` |
| target exists (create, rename, copy) | `<file>: already exists` | move it aside |
| write failed | `can't write <file>: <reason>` | check permissions and free space; no file was changed (a failure while renaming names the files already replaced) |
| `-i` without a terminal | `-i needs a terminal` | run it in a terminal, or apply the whole patch |
| `-i` with `-` | `-i can't read the patch from stdin` | pass the patch file's path |

When several files fail, every message is printed, and the error's help is the help for the
first failure. Usage errors (bad `-p`, `--context` below 5) come from clap and exit with 2.

## Changes to `review` (Feature 3 [contracts/cli.md](../../003-review-patch/contracts/cli.md))

- The last line of the output (stdout) is now three lines:

  ```text
  wrote resume.review.patch (2 changes)
    view:  copyholder view resume.review.patch
    apply: copyholder apply resume.review.patch
  ```

  When the document is in another folder, both commands use the path relative to the current
  folder, and `apply` also gets `-C <dir>` ([research R7](../research.md)).
- The patch check uses `apply --check` in-process. The "git missing" error is removed
  ([research R6](../research.md)).
