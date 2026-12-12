# Research: Render Markdown to PDF

**PDF writer: `krilla` 0.8.**
- *Why:* It subsets fonts and emits ToUnicode maps, which keeps text extractable. It also supports
  link annotations and keywords metadata. `draw_glyphs` takes per-glyph advances, and a settable
  `document_id` with no dates makes output deterministic. We disable `raster-images`.
- *Rejected:* `printpdf` has weaker subsetting and extraction. Generating HTML and printing it
  needs an external browser.

**Line breaking: Knuth–Plass over the whole paragraph, with TeX's defaults.**
- *Why:* the farmer specimens are TeX output, and SC-006 needs the same breaks.
- *Glue:* interword glue is the font's space width, stretching by ½ and shrinking by ⅓. After
  `.`, `?` and `!`, unless they follow a capital letter, it is wider by ⅓, which is TeX's space
  factor.
- *Penalties:* tolerance 200, hyphen penalty 50, and double-hyphen demerits 10000. FR-007b
  remains a hard rule.
- *Rejected:* greedy breaking, which gives visibly different breaks and loose lines.

**Shaping: `rustybuzz`** shapes each word, for the `liga` (fi, fl, ffi) and `kern` features TeX
applies. The cluster mapping passed to `draw_glyphs` keeps extracted text as "fi", not "ﬁ".

**Justification: real space glyphs with stretched advances.**
- *Why:* PDF's `Tw` operator doesn't apply to CID fonts. Placing each word separately loses the
  spaces in extracted text. Stretching the space glyphs keeps `"a b"` extractable as spaces.
- *Overfull lines:* a word wider than the line goes on a line of its own and is not stretched (or
  is hyphenated, if FR-007b allows it).

**Hyphenation: `hypher` (Knuth–Liang, embedded en-US patterns, no dependencies).**
- *How:* break points are tried only when a word won't fit on the line. The FR-007b rules filter
  which words and breaks are allowed.
- *Extraction:* the drawn hyphen glyph maps to U+00AD (soft hyphen) in the glyph-to-text mapping
  that `draw_glyphs` takes. Extractors then rejoin the word, and a test checks this with
  `pdf-extract`.
- *Rejected:* the `hyphenation` crate, which is heavier and has to load pattern files.

**Markdown: `pulldown-cmark` 0.13 with `offset_iter`.**
- *Why:* Byte offsets map to line numbers for errors. `ENABLE_SMART_PUNCTUATION` provides FR-003a. Tables are an option, and anything not in
  FR-003 is rejected as soon as its event appears.

**Front matter: TOML between `+++` lines** (`ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS`).
- *Why:* Templates already use the `toml` crate, so no second parser is needed. Unknown keys are
  rejected so typos don't pass silently.
- *Rejected:* YAML `---`. The serde YAML crates are unmaintained or have forked.

**Spelling: `spellbook` 0.4 with an embedded en_US Hunspell dictionary (SCOWL, permissive).**
- *Why:* It is pure Rust and Hunspell-compatible. User dictionaries are added with
  `Dictionary::add`.
- *Not checked:* link URLs, and words containing digits.

**Spelling on macOS: the system spell checker (`NSSpellChecker` through `objc2-app-kit` 0.3).**
- *Verified by a probe built with `#![forbid(unsafe_code)]`:* `sharedSpellChecker`, `setLanguage`,
  `setAutomaticallyIdentifiesLanguages` and `checkSpellingOfString_startingAt` are all safe bindings.
- *Settings:* language fixed to `en_US`, with automatic language detection off. With detection on,
  "teh", "speling" and "accomodate" were accepted.
- *Benefit:* words the user taught macOS ("Learn Spelling") are accepted too.
- *Gotchas:* the scan wraps around to the start of the text, so stop when the returned location is
  earlier than the start. Ranges are in UTF-16 units. It must be called on the main thread.
- *Fallback:* if `setLanguage` returns false, use `spellbook`. Copyholder dictionaries filter the
  results on both paths.
- *Determinism:* warnings may differ between machines, but the PDF doesn't (SC-004 holds).

**Fonts: Latin Modern Roman and TeX Gyre Heros (GUST Font License), compiled into the binary.**
- *Measured:* the specimens are pdfTeX output. They use LMRoman10 (Regular, Bold, Italic,
  BoldItalic), LMRoman12-Italic, LMRomanSlant10, LMRomanCaps10-Oblique, and NimbusSanL (Regular,
  Bold).
- *Choice:* Latin Modern is the OpenType release of those same faces. TeX Gyre Heros is GUST's
  open-source font derived from Nimbus Sans L, with the same metrics.
- *Bundled OTFs:* lmroman10 (regular, bold, italic, bolditalic), lmroman12 (regular, bold,
  italic), lmromanslant10 (regular), lmromancaps10 (regular, oblique), and texgyreheros
  (regular, bold, italic, bolditalic).
- *Optical size:* 12 pt faces are used at 11.5 pt and up, matching LaTeX's choice in the specimen.
- *Missing glyphs:* detected with `skrifa` charmap lookups.
- *Rejected:* Source Serif and Source Sans (they don't match the specimens), and system fonts
  (not reproducible across machines).

**Small caps: Latin Modern's real small-caps faces** (`lmromancaps10`), as the specimens use.
- *Limits:* Heros has no small caps, and there is no bold small caps, so templates asking for
  those are rejected when they load.
- *Rejected:* synthesized small caps, which look visibly different from the specimen.

**Matching the specimens (SC-006):**
- Every value in `contracts/files.md` was measured from the specimen PDFs by reading their text
  positions.
- A test renders the generic `samples/*-farmer.md`, reads the PDF with `lopdf`, and checks each
  element's font, size, edges and vertical gaps against those values.
- Line-break quality is unit-tested against small Knuth–Plass cases with known TeX breaks, not
  against the specimen text, which isn't in the repo.

**Header slots: each row is laid out on its own line.**
- *How:* left text starts at the left margin, right text ends at the right margin, and center text
  is centered on the page's text area.
- *Overlap:* if two slots would overlap, it is an error naming the row, which catches long values.
- *Height:* the row height is the tallest slot style × `line_height`.
- *Running header:* drawn with its baseline at `offset`. The page number is formatted with `{page}`
  as it is drawn, so its width is measured for each page.

**Up to date: a render record in the user cache directory.**
- *Key:* blake3 of the canonical source path.
- *Value:* blake3 of the source bytes, the template bytes, the template path, the tool version,
  and the PDF bytes.
- *Rejected:* a sidecar file next to the source, which clutters the folder. Embedding the hash in
  the PDF needs a PDF reader at runtime.

**Atomic write: `tempfile::NamedTempFile` in the target folder, then `persist`.**
- *Why:* Any failure leaves the earlier PDF untouched (FR-009). A read-only folder fails before
  anything is written.

**Lines over: overflow height ÷ the template's body line height, rounded up.**
