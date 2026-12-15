# Data Model: Fit a Document to Its Page Limit

These entities are new. `Layout`, `Document` and `TemplateSettings` come from Feature 1, and the
model-answer `Change` (find, replace, reason) from Feature 3.

| Entity | Fields | Rules |
|--------|--------|-------|
| `Origin` (on `PlacedLine`) | `line: usize` (document line of the item), `last: bool` | `None` for the header, running header, closing and table lines |
| `KeepOnPage` (template) | `heading: String`, `child: Option<usize>`, `page: usize` | `page` ≥ 1 and `child` ≥ 1, else a template error |
| `Problem` | `Over { lines, limit }` \| `Short { line, words }` \| `Placement { heading, page, ends_on, too_long }` \| `Alone { heading, page }` \| `RuleSkipped { heading, child }` | `RuleSkipped` is a warning, not something to fix |
| `Measure` | `lines_used: usize`, `problems: Vec<Problem>` | equal measures for equal text and template |
| `Pattern` | `long: String`, `short: String`, `saved: Option<String>`, `file: PathBuf` | rows with an empty `long` or `short` are skipped |
| `Cut` | `change: Change`, `round: usize`, `line: Option<usize>` (original line), `verdict: Kept { saved: usize, fixes, group: Option<usize> } \| Dropped { reason }` | check order is research R6, then R5 |
| `Outcome` | `before: Measure`, `after: Measure`, `cuts: Vec<Cut>`, `patch: Option<PathBuf>`, `warnings` | `patch` is `None` when nothing is kept |

## Flow

1. Measure. With no problems: `already fits`, and stop.
2. Consent.
3. Up to 3 rounds (research R5).
4. Build the patch from the original and the final copy, check it, and write it.
5. Report. If `Over` remains, exit 1.
