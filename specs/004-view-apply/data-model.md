# Data Model: View and Apply Review Patches

Everything here lives in memory. The only files written are those `apply` changes.

| Entity | Fields | Rules |
|--------|--------|-------|
| `ViewOptions` | `context: Option<usize>`, `show_whitespace`, `color: bool` | `context` ≥ 5 (clap rejects less); `None` = show whole lines |
| `ApplyOptions` | `strip` (default 1), `check`, `reverse`, `directory: Option<PathBuf>` | `-i` isn't a field: it filters the patch text before `apply` ([research R4](./research.md)) |
| `Notes` | `header: String`, `items: Vec<(line: usize, text: String)>` | present only when the first line starts with `copyholder review of ` |
| `ChangeBlock` | `file`, `old_start`, `removed: Vec<String>`, `added: Vec<String>`, `note: Option<String>` | at least one of `removed`/`added` is non-empty |
| `Step` | `Patched`, `Created`, `Deleted`, `Renamed(from, to)`, `Copied(from, to)` (a file path each) | printed as `patched x`, or `would patch x` with `--check` |

## Apply lifecycle

1. **Parse** the patch into one entry per file. A binary entry or no entries is an error.
2. **Resolve** each path: strip the `-p` components, refuse absolute paths and `..`, then join to
   `-C`.
3. **Plan**: apply every file's hunks in memory, collecting each failure.
4. **Commit**: only if no step failed and `--check` wasn't given. Write every temp file (copying
   permissions) first; if any write fails, remove them all and stop. Then rename each into place,
   then remove deleted files.

Any failure stops at step 3, so nothing is written (SC-002).
