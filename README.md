# copyholder
Dev job lifecycle LLM Assistant

## Applications

```sh
copyholder init                                  # creates bank/ with your reusable material
copyholder start "Acme, Inc." "Staff Engineer"   # creates acme-inc/staff-engineer/
```

`init` creates `bank/`: an empty `resume.markdown`, plus bullets, letter paragraphs, profiles,
email templates, work history, questions to ask and questions asked, each with an empty
`NEVER USE` section. It also sets up `.copyholder/config.toml` (see [Review](#review)).
`start` creates `<company>/<position>/` with a copy of the bank resume and
empty `jd.markdown`, `about.markdown` and `coverletter.markdown`.

Both commands only create files: anything that already exists is skipped and left untouched, so
running them again is safe and fills in only what's missing. Each prints what it created, what it
skipped and what to do next. Names become folder names by transliterating to ASCII, lowercasing
and joining words with `-`, so `"Acme, Inc."` and `acme inc` are the same application. Commands
run from any folder inside the workspace (the nearest folder holding `bank/`). Details:
[specs/002-workspace-start/spec.md](specs/002-workspace-start/spec.md).

## Review

```sh
copyholder review acme-inc/staff-engineer/resume.markdown   # writes resume.review.patch beside it
```

It ends by printing the `view` and `apply` commands for the patch it wrote.

`review` sends the document, the bank, `jd.markdown` and (if not empty) `about.markdown` to a
language model and writes its suggestions as a patch. The document itself is never changed.
Every change must cite its source, and code checks each one before it reaches the patch. A
change is dropped, and the drop reported, if it adds a NEVER USE item, if it has no source, or if
it adds a number or name that appears in neither the bank nor the document. The job description
isn't enough on its own.

`init` sets up the model in `.copyholder/config.toml`. On a terminal it asks for the provider and
model, and lists the models your Ollama server has. Otherwise it writes a commented template.
To redo the setup, delete the file and run `init` again. The file can also live in the user
config folder. It looks like this:

```toml
[review]
provider = "ollama"                # a local Ollama server; no key
model = "qwen3.8:27b-mlx"
# context = 16384                  # the context window to request

# or:
# provider = "anthropic"
# model = "claude-opus-5-5"
# api_key_env = "ANTHROPIC_API_KEY" # the variable's name; never put the key in the file
# effort = "high"
```

The first review in a workspace shows what will be sent and to whom, and asks first.
`--yes` agrees without asking. The answer is remembered per workspace, provider and model in the
user data folder (`$COPYHOLDER_DATA_DIR` overrides it).

`copyholder sample <dir>` creates a fake workspace with known traps and an `EXPECTED.markdown`
describing what a good review does. Use it to compare models and prompts. To change the
instructions, put your own `prompts/review.md` in `.copyholder/`. Details:
[specs/003-review-patch/spec.md](specs/003-review-patch/spec.md).

## Bank

```sh
copyholder bank acme-inc/staff-engineer/resume.markdown    # writes resume.bank.patch beside it
```

`bank` brings wording you tailored for one application back to the bank. Only the document's
lines that no bank line has are sent, with the bank, to the same model as `review`, using the
same consent. The model picks each line's bank file and heading, and whether it rewrites an
existing item. Code drops a change if:

- it isn't one of those lines;
- it nearly duplicates an existing item;
- it adds a NEVER USE item;
- it has a name or number found only in the job description, or nowhere.

The patch changes only `bank/`. Nothing is written until you apply it with the printed
`copyholder apply -C <workspace> …` command. Details:
[specs/005-bank-backport/contracts/cli.md](specs/005-bank-backport/contracts/cli.md).

## Fit

```sh
copyholder fit acme-inc/staff-engineer/resume.markdown    # writes resume.fit.patch beside it
```

`fit` lays the document out as `render` does and measures lines over the page limit, short last
lines (one or two words) and broken placement rules. It asks the `review` model for cuts, with
the same consent, and keeps each cut only if laying the document out again shows it saves a line
or fixes a problem without making a new one. Cuts only remove words, never a whole bullet; front
matter and tables are never touched. It runs up to 3 rounds. If the document still doesn't fit,
`fit` writes the cuts that helped and exits 1.

A template can require a section to end on a page; `child` picks the Nth subsection, such as the
most recent job:

```toml
[[keep_on_page]]
heading = "Experience"
child = 1
page = 1
```

Any bank file can hold a `Shortening patterns` heading with a table of long wording, short
wording and lines saved; a cut may then use a short form where the line has the long one.
Details: [specs/006-fit-page-limit/contracts/cli.md](specs/006-fit-page-limit/contracts/cli.md).

## View and apply

```sh
copyholder view acme-inc/staff-engineer/resume.review.patch      # notes, then old above new, word by word
copyholder apply -C acme-inc/staff-engineer acme-inc/staff-engineer/resume.review.patch
copyholder apply -i -C acme-inc/staff-engineer acme-inc/staff-engineer/resume.review.patch  # ask per change
```

These work as in [bodge](https://github.com/neilherriford/bodge) (`view --plain`, `--context [N]`,
`--show-whitespace`, `--display-only`; `apply -p N`, `--check`, `-R`, `-C DIR`) and take any
unified diff, not only review patches. `view OLD NEW` compares two files. `apply` writes every
file or none, and needs no git. Details:
[specs/004-view-apply/contracts/cli.md](specs/004-view-apply/contracts/cli.md).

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

`src/patch/` is ported from bodge (MIT License, Copyright (c) 2026 Neil Herriford).

Bundled fonts: Latin Modern Roman and TeX Gyre Heros, under the GUST Font License
(`assets/fonts/LICENSE-GUST-FONT.txt`). Bundled dictionary: SCOWL-derived en_US Hunspell
dictionary (`assets/dict/LICENSE`).
