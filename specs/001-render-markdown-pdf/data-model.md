# Data Model: Render Markdown to PDF

File formats are in [contracts/files.md](./contracts/files.md).

- **Document**
  - Fields: `path`, `front: Option<FrontMatter>`, `blocks: Vec<Block>`.
  - Rule: an empty `blocks` is an error.
- **FrontMatter**
  - Fields: `doc_type?`, `style?`, `keywords: Vec<String>`, `fields: BTreeMap<String, String>`, `urls: BTreeMap<String, String>`
    (link targets for fields written as `{ text, url }`).
- **Block**
  - Variants: `Heading { level: 1..=3, text: Inline }`, `Paragraph(Inline)`, `Bullets(Vec<Inline>)`,
    `Table(Vec<(Inline, Inline)>)`.
  - Every block carries `line: usize`.
- **Inline**
  - A sequence of `Span { text, bold, italic, link: Option<Url> }`.
- **Section**
  - A heading plus the blocks that follow it, up to the next heading of any level.
  - It is the unit kept together on one page (FR-006). A section with only a heading is glued to
    the next section.
- **DocType** / **StyleName**
  - Validated name newtypes. StyleName defaults to the DocType (FR-005).
- **Template**
  - Fields: `source: TemplateSource { Project(path) | User(path) | Builtin }`, `bytes`,
    `settings: TemplateSettings`.
- **TemplateSettings**
  - Fields: `page_limit?`, `page_size`, `family`, `styles: map<name, TextStyle>`,
    `elements: ElementStyles`, `section_overrides`, `links: map<field, prefix>`,
    `first_page: PageSpec`, `later_pages: Option<PageSpec>`, `closing: Vec<Row>`, `top_skip`,
    `link_color`, `bullets`, `table`.
  - Every style reference is resolved when the template loads, so a bad name fails early.
- **PageSpec**
  - Fields: `margins`, plus either `header: Vec<Row>` and `header_gap` (first page) or
    `running_header: Option<RunningHeader { offset, row: Row }>` (later pages).
- **Row**
  - Fields: `space_before: f32` (default 0), and either `left?`, `center?`, `right?` or
    `spread: Vec<Slot>`.
  - Each slot is a `Slot { lines: Vec<Vec<Literal | Field(name) | Page>>, style }`.
- **TextStyle**
  - Fields: `family`, `size`, `bold`, `shape: Upright | Italic | Slanted`, `small_caps`, `color`,
    `line_height`, `space_before`, `space_after`.
  - It resolves to a bundled **Face** when the template loads (FR-005d).
- **Layout**
  - Fields: `pages: Vec<Page>`, where each page holds positioned glyph runs and link rectangles.
  - Also `overflow_lines: Option<u32>`.
- **Warning**
  - Variants: `Spelling { line, word }`, `SectionSplit { line }`, and `UnusedField { name }`.
- **RenderRecord**
  - Fields: `input_hash`, `pdf_hash`.
  - Stored per source path in the cache directory (see research).

**Pipeline states:** Parsed → Typed → Templated → LaidOut. If the page limit is passed, the run
ends in OverLimit (error, nothing written). Otherwise it ends in Written, or in UpToDate when it
short-circuits after Templated.
