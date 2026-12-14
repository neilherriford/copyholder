# Data Model: Backport a Tailored Document into the Bank

These entities are new. `ReviewConfig`, `ConsentRecord` and `Sources` are reused from Feature 3
([data-model](../003-review-patch/data-model.md)).

| Entity | Fields | Rules |
|--------|--------|-------|
| `Candidate` | `line: usize` (1-based, in the document), `text: String` (the line as written) | not already in the bank and not front matter (research R2); unique by its words |
| `BankFile` | the enum `Bullets`, `Profiles`, `LetterParagraphs`, `EmailTemplates`, `WorkHistory` | maps to `bank/<kebab-name>.markdown`; nothing else is a target |
| `BankChange` | `file: BankFile`, `heading: String`, `kind: New \| Rewrite`, `replaces: String`, `line: String`, `candidate: usize`, `quote: String`, `reason: String` | `replaces` is non-empty only for `Rewrite`; `line` is a single line |
| `Checked` | `change: BankChange`, `verdict: Kept { new_heading: bool } \| Dropped { reason }` | check order is research R5 |
| `Outcome` | `observations`, `candidates: usize`, `checked: Vec<Checked>`, `patch: Option<PathBuf>`, `warnings` | `patch` is `None` when nothing is kept |

## Flow

1. Gather the sources ([Feature 3](../003-review-patch/data-model.md)) and find the candidates.
2. If there are none, stop: `nothing to bank`. Nothing is sent and consent isn't asked.
3. Get consent, send, then parse the answer.
4. Check each change.
5. Edit the bank texts in memory, build the diff and check it.
6. Write the patch.
