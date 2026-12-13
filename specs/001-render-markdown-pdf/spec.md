# Feature Specification: Render Markdown to PDF

**Feature Branch**: `001-render-markdown-pdf`

**Created**: 2026-12-11

**Status**: Draft

**Input**: User description: "Feature 1: render a markdown document to a PDF via `copyholder render <document>`."

## Clarifications

### Session 2026-12-11

- Q: Bold, italic, links: styled or rejected? → A: All three supported; links clickable.
- Q: No front matter or no `type`? → A: Infer type from file name; error if none matches.
- Q: Where are templates and the user dictionary found? → A: Nearest `.copyholder/`, then user
  config, then built-in; dictionaries combined.
- Q: Which English for spell-check? → A: US English only.
- Q: How are dashes and quotes converted? → A: TeX-style (`--` → –, `---` → —, curly quotes).
- Q: How is a table's header row drawn? → A: Hidden if all its cells are empty, otherwise bold.
- Added by the user: body text is justified and hyphenated on every page (FR-007a, FR-007b).
- Added by the user: the `farmer-cover` layout (FR-005c), plus row spacing, a closing block, and
  multi-line fields in templates.
- Added by the user: the specimens in `farmer-samples/` are the source for the farmer styles, and
  only open-source fonts are allowed, chosen to match TeX output as closely as possible (FR-005d).
  The values measured from the specimens are the reference (FR-005c), and the specimens are not
  committed.
- Added by the user: the `farmer-resume` layout and the template capabilities needed to define it
  (FR-005b, FR-005c).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Render a resume (Priority: P1)

A developer runs `copyholder render resume.md` and gets `resume.pdf` beside it, ready to print or send.

**Why this priority**: It's the core value; every other story builds on it.

**Independent Test**: Render a sample resume; the PDF exists next to it, fits the page limit, and
the source is byte-identical to before.

**Acceptance Scenarios**:

1. **Given** a valid resume, **When** rendered, **Then** a same-named PDF appears beside it, within
   the resume page limit, with the template's first-page header at the top.
2. **Given** an existing PDF from different content, **When** rendered, **Then** the PDF is replaced.
3. **Given** a resume with `style = "farmer-resume"`, **When** rendered, **Then** the output follows
   that layout (FR-005c), including its later-page running header.

---

### User Story 2 - Keywords are findable (Priority: P2)

Front matter keywords are stored in the PDF metadata, and the PDF text can be extracted.

**Why this priority**: Applicant tracking systems must be able to read the document.

**Independent Test**: Extract the text and metadata from a rendered PDF and look for each keyword.

**Acceptance Scenarios**:

1. **Given** front matter with keywords, **When** rendered, **Then** every keyword is present in the
   PDF metadata and in the text extracted from the PDF.

---

### User Story 3 - Over the limit is caught (Priority: P3)

**Independent Test**: Render content one line longer than the limit while an older PDF exists.

**Acceptance Scenarios**:

1. **Given** content N lines over the limit, **When** rendered, **Then** stderr says it is N lines
   over and suggests trimming, the exit status is non-zero, and any earlier PDF is unchanged.

---

### User Story 4 - Spelling warnings (Priority: P4)

**Independent Test**: Render a document that contains a misspelling and a technical term, then add
the term to the user dictionary and render again.

**Acceptance Scenarios**:

1. **Given** unknown words, **When** rendered, **Then** each is listed as a warning with its line
   number, and the PDF is still written.
2. **Given** a word added to the user dictionary, **When** rendered, **Then** it is not reported.

---

### User Story 5 - Unchanged source is skipped (Priority: P5)

**Acceptance Scenarios**:

1. **Given** the source and its template are unchanged since the last successful render, **When**
   rendered, **Then** the tool prints "up to date" and does not rewrite the PDF.
2. **Given** either one changed, **When** rendered, **Then** the PDF is regenerated.

---

### User Story 6 - Unsupported markdown is reported (Priority: P6)

**Acceptance Scenarios**:

1. **Given** an unsupported element (e.g. a code block or image), **When** rendered, **Then** stderr
   names the element and its line, lists the supported elements, the exit status is non-zero, and
   no PDF is written.

### Edge Cases

- **Empty file**: error saying there is nothing to render.
- **Missing front matter, or no type in it**: the type is inferred from the file name (FR-004a).
  Without front matter, any template header that uses fields is an error (FR-005b).
- **Section longer than a page**: for a style with a page limit, this is reported as over the limit.
  For notes, the section starts on a new page, is split across pages, and a warning is shown.
- **Table without exactly two columns**: error naming the line and its column count.
- **Non-ASCII characters**: rendered and extractable. A character the template font cannot show is
  an error naming the line, never silently dropped.
- **Very long line**: wraps within the margins. A single word wider than the line is placed on
  its own line and not stretched.
- **Template missing or unreadable**: error naming the template path and the reason. A style with
  no template lists the available styles.
- **Header field missing**: error naming the field and the template that uses it.
- **Unused front matter field**: a warning naming it, which catches typos.
- **Output location read-only**: error naming the path and suggesting a fix. The source and any
  earlier PDF are unchanged.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `copyholder render <document>` MUST write `<name>.pdf` in the source's directory.
- **FR-002**: Commands MUST NOT modify a source document.
- **FR-003**: Supported markdown is limited to headings (levels 1–3), single-level bullets,
  two-column tables, and plain paragraphs, with inline bold, italic, and links (clickable in the PDF,
  link text extractable). Any other element MUST be an error that names its line.
- **FR-003a**: Punctuation MUST be converted TeX-style: `--` becomes an en dash, `---` an em dash,
  and straight quotes become curly quotes.
- **FR-003b**: A table header row whose cells are all empty (`| | |`) MUST be hidden. A non-empty
  header row MUST be drawn in bold above the data rows.
- **FR-004**: Optional front matter MAY hold `type`, `style`, `keywords`, and any other text
  fields (e.g. `name`, `title`, `email`), which template headers display (FR-005b). The keywords MUST
  be in the PDF metadata.
- **FR-004a**: When `type` is absent, it MUST be inferred from the file name: the name (without
  extension, case-insensitive) equals a type or starts with `<type>-` or `<type>_`, with the
  longest match winning (`cover-letter-acme.md` → `cover-letter`). With no match, the render MUST
  fail with an error that says to add `type = "<type>"` to the front matter and lists the
  available types. An explicit `type`
  always wins.
- **FR-005**: A style is a TOML template. A document's style is `style` from its front matter,
  defaulting to its type. A template sets the page limit (or none), page size, and the margins,
  per-style fonts and spacing, and headers in FR-005b, and nothing else. Built-in templates MUST exist
  for `farmer-resume`, `farmer-cover` and `notes`. The default `resume` and `cover-letter`
  styles are the same as `farmer-resume` and `farmer-cover`.
  `notes` has no page limit.
- **FR-005a**: A template MUST be looked up first in the nearest `.copyholder/` folder (in the
  document's folder or any parent folder), then in the user's Copyholder config folder, then among
  the built-in templates. The first one found is used. User dictionaries from the project and user
  levels MUST be combined. The list of available styles in errors MUST cover all three levels.
- **FR-005b**: A template MUST be able to define:
  - named text styles: family (`serif` or `sans`), size, bold, italic or slanted, small caps,
    color, and space before and after;
  - which style each markdown element uses, with overrides inside a section named by its heading;
  - table column styles and the second column's offset;
  - the bullet indent and hanging bullet position;
  - the link color;
  - separate margins for the first page and later pages;
  - a first-page header made of rows. A row has left, center and right slots, or a list of items
    spread evenly across the full width;
  - a running header on later pages, placed a set distance from the top;
  - extra space before any header row;
  - a closing block of rows placed right after the body, kept together on one page.

  Slot text mixes literal text with front matter fields and the page number. A field value that
  contains line breaks fills one line per break. Each field MAY be marked as a link (`mailto:`,
  `tel:`, or `https://`).
- **FR-005c**: `farmer-resume` and `farmer-cover` MUST reproduce the layout of the specimens
  `resume.pdf` and `cover-letter.pdf`: the same fonts, sizes, positions, spacing and link color.
  The values measured from the specimens are in [contracts/files.md](./contracts/files.md) and are
  the reference, so the specimens themselves are not needed by tests. These values replace the
  sizes first described for these styles.
- **FR-005d**: Only open-source fonts are bundled:
  - Latin Modern Roman as `serif`, with its 10 pt and 12 pt optical sizes and its slanted and
    small-caps faces;
  - TeX Gyre Heros as `sans` (the open-source equivalent of the specimen's Nimbus Sans).

  A style that asks for a face these fonts don't have (e.g. bold small caps) is an error when the
  template loads.
- **FR-006**: A section (a heading and its content up to the next heading of any level) MUST NOT be
  split across pages, except as allowed in Edge Cases. A heading MUST NOT be the last thing on a
  page, so a parent heading moves with its first sub-section.
- **FR-007**: The PDF MUST contain selectable, searchable text and no images.
- **FR-007a**: Paragraph and bullet text MUST be fully justified and hyphenated (US English) on
  every page, and the last line of each paragraph or bullet is left-aligned. Line breaks are
  chosen for the paragraph as a whole, TeX-style (Knuth–Plass), with ligatures, kerning and wider
  sentence spacing. Headings, header slots and table cells are neither justified nor hyphenated.
  These rules are fixed, not template settings.
- **FR-007b**: Hyphenation MUST NOT break front matter keywords, words with capitals or digits,
  URLs, or words shorter than 6 letters. Each side of a break MUST keep at least 3 letters, and
  there MUST be no more than 2 hyphenated lines in a row. Text extracted from the PDF MUST read the
  hyphenated word whole (SC-002).
- **FR-008**: Words not in the US English dictionary (body text only, not front matter) MUST be
  reported as warnings with line numbers and MUST NOT block rendering.
  Words in the user dictionary MUST NOT be reported.
- **FR-009**: If a render would go over the page limit, the tool MUST report how many lines over,
  exit non-zero, and leave any earlier PDF unchanged. No failed render may change the earlier PDF.
- **FR-010**: If the source and the template that resolves (FR-005a) are unchanged since the last
  successful render, the same template still resolves, and the PDF still exists, the tool MUST
  print "up to date" and not rewrite the PDF.
- **FR-011**: The same inputs MUST produce byte-identical PDFs.
- **FR-012**: Errors MUST follow Constitution Principle II. The exit status MUST be 0 for a
  successful render or "up to date", and non-zero for any error.

### Key Entities

- **Document**: a markdown source with optional front matter.
- **Template (style)**: layout settings, text styles, and headers (FR-005, FR-005b).
- **User dictionary**: words to accept, one per line.
- **Render record**: the information needed to decide "up to date".

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of rendered PDFs are within their template's page limit.
- **SC-002**: Text extraction finds 100% of front matter keywords in every rendered PDF.
- **SC-003**: No source document is changed by any command, including failed ones.
- **SC-004**: Rendering the same inputs twice produces identical files.
- **SC-005**: A two-page resume renders to under 100 KB in under 1 second.
- **SC-006**: Rendering the generic farmer samples:
  - Every element's font, size and left or right edge is within 1 pt of the measured values.
  - Every vertical gap between kinds of element (header row to row, heading to body, paragraph to
    paragraph, and so on) is within 1 pt of the measured values.
  - The page count matches the specimen's.

## Assumptions

- Plain paragraphs are supported because cover letters and notes need them.
- The front matter is a delimited block at the top of the file.
- `farmer-cover`: `date`, `company`, `company_address`, `salutation` and `valediction` are front
  matter fields. The date is never taken from the clock, because that would break FR-011.
- `farmer-resume` has a page limit of 2, and `farmer-cover` has a limit of 1.
- Out of scope: LLM suggestions, patches, interview notes, mock interviews, and the editor plugin.
