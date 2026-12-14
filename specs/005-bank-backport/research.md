# Research: Backport a Tailored Document into the Bank

## R1. Reuse `review`'s pieces, not its flow

- **Decision**: a new `bank` module. It calls `review`'s config, consent, provider, sources,
  token and NEVER USE helpers, and the patch file naming. Three of those are generalised rather
  than copied:
  - `ask_model` takes the schema and the parser;
  - the consent preview takes the command name and the list of what is sent;
  - `patch::write` takes the suffix (`review` or `bank`).
- **Rationale**: FR-008 needs the same config, consent and provider behaviour. Shared code keeps
  them from drifting apart.
- **Alternatives**: a mode flag inside `review()` (mixes two flows and two answer shapes).

## R2. Candidates

- **Decision**:
  - Normalise a line to its words: strip list markers and emphasis as `checks::tokens` does,
    lowercase, and split on anything that isn't a letter or digit.
  - A body line is a candidate when its word sequence is not a contiguous run inside the words
    of any single line of any bank file. Every bank file counts, including `resume.markdown` and
    the two question files.
  - Front matter, blank lines, headings and lines with no words are never candidates.
  - The same text twice is one candidate, at its first line.
- **Rationale**: this is clarification 2: only a change in the words makes a candidate. A
  shortened bank bullet in the document is not new wording.

## R3. What is sent

- **Decision**: the system prompt is `prompts/bank.md` (built in at `assets/prompts/bank.md`,
  overridable as `review.md` is). The user message holds:
  - every bank file except the bank `resume.markdown` (needed for placement and rewrites);
  - the NEVER USE list;
  - the candidates, numbered by their document line.

  Not sent: the rest of the document, the job description and `about.markdown`.
- **Rationale**: FR-002. The job description is only needed for the check in R5, which runs in
  code.

## R4. Model answer

- **Decision**: a JSON schema (contracts/model-answer.md) with `observations` and `changes`.
  Each change has `file` (an enum of the five files), `heading`, `kind` (`new` or `rewrite`),
  `replaces`, `line`, `candidate` (its document line number), `quote` and `reason`. Parsing,
  retries and truncation work as in `review`.

## R5. Checks, in order (first failure decides)

1. The quote matches the candidate at line `candidate` after normalising (R2); else
   "unsourced".
2. Each candidate is used once; else "same candidate as change N".
3. A rewrite's `replaces` matches exactly one line of the target file, excluding the NEVER USE
   section; else "doesn't match the bank".
4. A new line whose `patch::diff::ratio` with any item in the target file is ≥ 0.75 is dropped:
   "near-duplicate of "…"; mark it a rewrite". 0.75 is stricter than `view`'s 0.5 for pairing
   lines; at 0.5, unrelated bullets that share phrasing would collide.
5. NEVER USE, as in `review` (whole word, ignoring case), naming the item and its file.
6. Facts: each token of the added line is checked as in Feature 3, with this order:
   - in the job description but in no bank file: `"X" is only in the job description`;
   - in neither the bank nor the quoted line: `"X" is in neither the bank nor the document`.

   With clarifications 1 and 3, there's no other fact rule.
7. `line` must be one line; else "more than one line".

## R6. Building the new bank text

- **Decision**: edits happen in memory, per file.
  - A rewrite replaces the matched line.
  - A new line goes after the last non-blank line of its heading's section. That section ends
    at the next heading of the same or higher level, or at `## NEVER USE`.
  - If the heading is missing, `## <heading>`, a blank line and the line are inserted before
    `## NEVER USE`, or at the end of the file.
  - An empty heading means the file's top section, after the `#` title.
  - A missing file is created as `# <Title>`, the section, then an empty `## NEVER USE`.

  The patch is one unified diff per changed file, with paths `a/bank/<file>` and
  `b/bank/<file>`, or `/dev/null` for a new file.
- **Check**: copy the touched bank files into a temporary folder, apply the patch with
  `patch::apply` (`-p 1`), and compare each result with the expected text, as `review` does
  since Feature 4.

## R7. Notes, and `view` and `apply -i`

- **Decision**: the notes start with `copyholder bank of <document>: <provider> <model>`. Each
  item reads `N. bank/bullets.markdown line L: new under "Qux Corp", from document line 12.
  Reason: …`.
  - `patch::notes` accepts both the `review of` and `bank of` headers.
  - It parses an optional file before `line`.
  - `for_line` prefers notes for the block's own file.
- **Rationale**: a bank patch spans several files, so a line number alone could match the wrong
  note in `apply -i`.
