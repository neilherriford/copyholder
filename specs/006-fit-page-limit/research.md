# Research: Fit a Document to Its Page Limit

## R1. Measuring from the real layout

- **Decision**: `fit` calls the same pipeline as `render`, minus the PDF:
  `Document::parse` → `doctype::resolve` → `Locations::load` → `paginate::layout`. Fonts are
  loaded once per run. Two small additions make the layout traceable to the source:
  - `PlacedLine.origin: Option<Origin>`, with `Origin { line, last }`. `line` is the document
    line of the paragraph, bullet item or heading; `last` marks that item's last placed line.
  - The parser records each bullet item's source line (`Block.item_lines`). Today bullets carry
    only the list's first line.
- **Rationale**: SC-005 needs `fit`'s numbers to equal `render`'s. Only the same layout gives
  that.
- **Alternatives**: estimating line counts from character widths (doesn't match the
  Knuth–Plass breaks).

## R2. What counts as a problem

From one `Layout`:

- **Over**: `overflow_lines`, as `render` reports it.
- **Short last line**: a paragraph or bullet item with at least two placed lines whose last line
  has one or two words. Words are whitespace-separated runs of the line's text.
- **Keep-on-page**: a rule's section ends on a page after its `page`. The section runs from its
  heading to the next heading of the same or a higher level.
- **Alone at the bottom**: a heading that is the last body line on its page, with its section
  continuing on the next page.

**Lines used** is the number of placed body lines, meaning every line that isn't the header or
the running header. A cut *saves a line* when lines used drops.

## R3. Keep-on-page rules in templates

- **Decision**: a new optional template table:

  ```toml
  [[keep_on_page]]
  heading = "Experience"   # matched by text, ignoring case
  child = 1                # optional: the Nth subsection under it (1 = the most recent job)
  page = 1
  ```

  Templates are shared across documents, and the most recent job's heading differs in each one,
  so `child` picks it by position. A rule whose heading (or child) isn't found gives a warning
  and is skipped. `render` ignores the rules.
- **Alternatives**:
  - a heading text alone (can't name "the first job" in a shared template);
  - a rule in the document's front matter (the request says it's a template setting).

## R4. Shortening patterns

- **Decision**: in each bank file, a heading `Shortening patterns` (any level, ignoring case)
  followed by a two- or three-column table: long, short, and lines saved. The header row is
  skipped. Every row from every bank file is sent, as a list, after the built-in instructions in
  `assets/prompts/fit.md` (overridable as `prompts/fit.md`).

## R5. Rounds and cut testing

- **Decision**: at most 3 rounds. Each round:
  1. measure the current copy, and stop if nothing is wrong;
  2. send the copy, the problems and the candidates; get changes, as find and replace;
  3. run the static checks (R6);
  4. try each surviving change alone, in order, against the current copy, and lay it out again;
  5. keep it, and make it the current copy, if lines used drop, a short last line goes away,
     or a placement or lone-heading problem goes away, with no new short last line, no newly
     broken rule and no heading newly alone at the bottom;
  6. lay out the leftovers together on the current copy, and keep them as a group by the same
     test (clarification 3); otherwise each is dropped as "saves no line".
- Rounds also stop early when a round keeps nothing, since the next request would be the same.
- **Line numbers**: the copy tracks each line's line in the original document, so notes, the
  report and `apply -i` always point at the original, even after a cut joins lines.
- **Cost**: a layout of a 2-page resume takes milliseconds, so even 3 rounds of about 20
  changes is about 100 layouts.

## R6. Static checks (before any layout)

The first failure decides:

1. `find` is whole lines matching exactly once (review's `locate`, made `pub(crate)`).
2. It doesn't overlap an earlier change of the same round.
3. It doesn't touch front matter (which holds the header block) or a table's lines.
4. Its replacement keeps some words in every item it replaces ("removes a whole item",
   clarification 2), and doesn't split one item into two.
5. Every word of the replacement is in the replaced text, ignoring case and punctuation. The
   exception is words from a pattern's short form, when that pattern's long form is in the
   replaced text (clarification 1).
6. NEVER USE, as in `review`.

## R7. Patch, exit status, consent

- **Patch**: notes start with `copyholder fit of <file>: <provider> <model>`, then one item per
  kept change: `N. line L: saves K lines. Reason: …`. A group's items read
  `saves K lines with changes M–N`. Then the diff of the original against the final copy. It is
  checked with `review::patch::check` and written with suffix `fit`. As in `review`, it is
  applied with `apply -C <document's folder>`.
- **Still over after the last round**: the patch, if any, is written, the report is printed,
  then `Error::StillOver { path, lines }` exits 1.
- **Consent**: as in `review`, with a shared record. The preview lists the document and
  `shortening patterns from N bank files`.
