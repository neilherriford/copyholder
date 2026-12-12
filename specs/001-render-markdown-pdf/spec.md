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

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Render a resume (Priority: P1)

A developer runs `copyholder render resume.md` and gets `resume.pdf` beside it, ready to print or send.

**Why this priority**: It's the core value; every other story builds on it.

**Independent Test**: Render a sample resume; the PDF exists next to it, fits the page limit, and
the source is byte-identical to before.

**Acceptance Scenarios**:

1. **Given** a valid resume, **When** rendered, **Then** a same-named PDF appears beside it, within
   the resume page limit, with the name and contact row at the top.
2. **Given** an existing PDF from different content, **When** rendered, **Then** the PDF is replaced.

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
  Without front matter there is no name or contact block.
- **Section longer than a page**: for a type with a page limit, this is reported as over the limit.
  For notes, the section starts on a new page, is split across pages, and a warning is shown.
- **Table without exactly two columns**: error naming the line and its column count.
- **Non-ASCII characters**: rendered and extractable. A character the template font cannot show is
  an error naming the line, never silently dropped.
- **Very long line**: wraps within the margins. A single word wider than the line is placed on
  its own line and not stretched.
- **Template missing or unreadable**: error naming the template path and the reason. A type with no
  template lists the available types.
- **Output location read-only**: error naming the path and suggesting a fix. The source and any
  earlier PDF are unchanged.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `copyholder render <document>` MUST write `<name>.pdf` in the source's directory.
- **FR-002**: Commands MUST NOT modify a source document.
- **FR-003**: Supported markdown is limited to headers (levels 1–3), single-level bullets,
  two-column tables, and plain paragraphs, with inline bold, italic, and links (clickable in the PDF,
  link text extractable). Any other element MUST be an error that names its line.
- **FR-004**: Optional front matter MAY hold `name`, `contact`, `keywords`, and `type`. The name
  and contact row MUST appear at the top of the first page. The keywords MUST be in the PDF metadata.
- **FR-004a**: When `type` is absent, it MUST be inferred from the file name: the name (without
  extension, case-insensitive) equals a type or starts with `<type>-` or `<type>_`, with the
  longest match winning (`cover-letter-acme.md` → `cover-letter`). With no match, the render MUST
  fail with an error that says to add `type:` and lists the available types. An explicit `type`
  always wins.
- **FR-005**: Each type MUST have one TOML template that sets the page limit (or none), margins,
  fonts, and spacing, and nothing else. Built-in templates MUST exist for `resume`, `cover-letter`,
  and `notes`. `notes` has no page limit.
- **FR-005a**: A template MUST be looked up first in the nearest `.copyholder/` folder (in the
  document's folder or any parent folder), then in the user's Copyholder config folder, then among
  the built-in templates. The first one found is used. User dictionaries from the project and user
  levels MUST be combined. The list of available types in errors MUST cover all three levels.
- **FR-006**: Sections (a header and its content up to the next header of the same or higher
  level) MUST NOT be split across pages, except as allowed in Edge Cases.
- **FR-007**: The PDF MUST contain selectable, searchable text and no images.
- **FR-007a**: Paragraph and bullet text MUST be fully justified, with the last line of each
  paragraph or bullet left-aligned. Headers, the name and contact row, and table cells stay
  left-aligned. Justification is fixed, not a template setting.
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
- **Template**: per-type layout settings (page limit, margins, fonts, spacing).
- **User dictionary**: words to accept, one per line.
- **Render record**: the information needed to decide "up to date".

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of rendered PDFs are within their template's page limit.
- **SC-002**: Text extraction finds 100% of front matter keywords in every rendered PDF.
- **SC-003**: No source document is changed by any command, including failed ones.
- **SC-004**: Rendering the same inputs twice produces identical files.
- **SC-005**: A two-page resume renders to under 100 KB in under 1 second.

## Assumptions

- Plain paragraphs are supported because cover letters and notes need them.
- The front matter is a delimited block at the top of the file.
- Out of scope: LLM suggestions, patches, interview notes, mock interviews, the editor plugin, and
  cover letter template options beyond the page limit and spacing.
