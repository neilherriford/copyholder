# copyholder
Dev job lifecycle LLM Assistant

## Applications

```sh
copyholder init                                  # creates bank/ with your reusable material
copyholder start "Acme, Inc." "Staff Engineer"   # creates acme-inc/staff-engineer/
```

`init` creates `bank/`: an empty `resume.markdown`, plus bullets, letter paragraphs, profiles,
email templates, work history, questions to ask and questions asked, each with an empty
`NEVER USE` section. `start` creates `<company>/<position>/` with a copy of the bank resume and
empty `jd.markdown`, `about.markdown` and `coverletter.markdown`.

Both commands only create files: anything that already exists is skipped and left untouched, so
running them again is safe and fills in only what's missing. Each prints what it created, what it
skipped and what to do next. Names become folder names by transliterating to ASCII, lowercasing
and joining words with `-`, so `"Acme, Inc."` and `acme inc` are the same application. Commands
run from any folder inside the workspace (the nearest folder holding `bank/`). Details:
[specs/002-workspace-start/spec.md](specs/002-workspace-start/spec.md).

## Render a document to PDF

```sh
cargo install --path .
copyholder render resume.md      # writes resume.pdf next to it
```

The source is never changed. The PDF is overwritten on each render, unless nothing changed since
the last one, in which case copyholder prints `resume.pdf is up to date`. Exit status is 0 on
success, 1 on an error, and 2 for bad usage. Errors and warnings go to stderr with a `help:` line.

**Markdown:** headings (`#`–`###`; levels are relative, so the shallowest heading is a section whether you write `#` or `##`), single-level `-` bullets, two-column tables, paragraphs,
`**bold**`, `*italic*` and `[links](url)`. Anything else is an error naming its line. `--` and
`---` become en and em dashes, and quotes become curly. A table header row of empty cells
(`| | |`) is hidden.

**Front matter** is TOML between `+++` lines at the top:

```toml
+++
type = "resume"              # else taken from the file name (resume-acme.md → resume)
style = "farmer-resume"      # optional; defaults to the type
keywords = ["Rust", "Go"]    # stored in the PDF metadata, never hyphenated
name = "Foo Bar"             # any other key is a field the template can show
github = "github.com/foobar" # linked as https://github.com/foobar (the template's prefix)
linkedin = { text = "linkedin.com/in/foo-bar", url = "https://www.linkedin.com/in/foo-bar/" }
+++
```

A field written as `{ text, url }` shows `text` and links to `url` exactly.

See `samples/` for complete documents.

## Styles

Built in: `resume` and `cover-letter` (the same as `farmer-resume` and `farmer-cover`), and
`notes` (no header, no page limit). A style is a TOML template. Copyholder looks for
`<style>.toml` in the nearest `.copyholder/templates/` folder, then in your config folder's
`templates/` (on macOS `~/Library/Application Support/copyholder/`), then among the built-ins.
The template format is described in
[specs/001-render-markdown-pdf/contracts/files.md](specs/001-render-markdown-pdf/contracts/files.md).

## Spelling

Unknown words in the body are listed as warnings and never block rendering. macOS uses the system
spell checker set to US English, so words you taught macOS are accepted. Elsewhere copyholder uses
a bundled US English dictionary. To accept more words, list them one per line in
`.copyholder/dictionary.txt` or in `dictionary.txt` in your config folder.

## Up to date

Render records live in the platform cache folder, or in `$COPYHOLDER_CACHE_DIR` if it is set.

## Licenses

Bundled fonts: Latin Modern Roman and TeX Gyre Heros, under the GUST Font License
(`assets/fonts/LICENSE-GUST-FONT.txt`). Bundled dictionary: SCOWL-derived en_US Hunspell
dictionary (`assets/dict/LICENSE`).
