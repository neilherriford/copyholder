# File Contracts

## Front matter

This is TOML between `+++` lines, on line 1 of the document.

- Reserved keys: `type`, `style`, and `keywords` (an array).
- Every other key MUST hold a string. Those strings are fields that template slots can use.
- A field MAY instead be `{ text = "...", url = "..." }`: `text` is shown and `url` is the link
  target, used instead of the template's `[links]` prefix.
- A field that the template never uses gets a warning.

```toml
+++
type = "resume"
style = "farmer-resume"
keywords = ["Rust", "distributed systems"]
name = "Ada Lovelace"
title = "Staff Engineer"
city = "Portland"
state = "OR"
email = "ada@example.com"
phone = "+1 503 555 0100"
linkedin = "linkedin.com/in/ada"
github = { text = "github.com/ada", url = "https://github.com/ada?tab=repositories" }
+++
```

## Template: `<style>.toml`

Unknown keys are an error. Lengths are in PostScript points (72 pt = 1"). TeX's 10 pt is 9.96 pt
in these units.

**Styles.** Each style has these keys. Only `size` is required.

| Key | Default | Notes |
|-----|---------|-------|
| `family` | `serif` | `serif` = Latin Modern Roman, `sans` = TeX Gyre Heros |
| `size` | — | required |
| `bold` | false | |
| `italic` | false | not with `slanted` |
| `slanted` | false | not with `italic` |
| `small_caps` | false | |
| `color` | `#000000` | |
| `line_height` | 1.2 | × size; the baseline-to-baseline distance |
| `space_before` | 0 | |
| `space_after` | 0 | |

**Choosing a font face:**
- Sizes of 11.5 pt and up use Latin Modern's 12 pt optical size where one exists.
- A combination of options with no matching face is an error.

**Vertical spacing:**
- The gap between two blocks is the earlier block's `space_after` plus the later block's
  `space_before`.
- A heading's `space_before` is dropped right after another heading, and at the top of the body.
  Other elements keep theirs, and a negative value pulls the element up.
- On each page, the first baseline of the body is `top_skip` below the top margin, or the line's
  tallest glyph if that is taller.

**Slots and rows:**
- Slots are `{ text, style }`. `{field}` and `{page}` are replaced, `{{` gives a literal brace, and
  a newline starts a new line.
- A row has `left` / `center` / `right` slots, or `spread = [slot, …]`. A spread row places its
  first item at the left margin and ends its last at the right margin, with equal gaps between
  items.
- A row's baseline is `space_before` plus its tallest style's line height below the previous
  baseline.

### Built-in `farmer-resume.toml` (measured from `farmer-samples/resume.pdf`)

```toml
page_limit = 2
page_size = "letter"
top_skip = 9.96
link_color = "#0000ff"

[styles]
body    = { size = 9.96, space_after = 5.98 }
name    = { size = 20.66, bold = true, italic = true }
label   = { size = 9.96, bold = true }
link    = { size = 9.96 }
section = { size = 11.96, italic = true, small_caps = true, line_height = 1.1667, space_before = 7.95, space_after = 6.43 }
entry   = { size = 11.96, italic = true, line_height = 1.1667, space_before = 7.95, space_after = 6.43 }
project = { size = 9.96, bold = true, space_after = 5.98 }
term    = { size = 9.96, italic = true }
table   = { size = 9.96, space_before = -2.58 }
running = { size = 9.96, slanted = true }
page_no = { size = 9.96 }

[elements]
h1 = "section"
h2 = "entry"
h3 = "entry"
paragraph = "body"
bullet = "body"
table = "table"
table_first_column = "term"
table_header = "label"        # bold; used only when the header row isn't empty (FR-003b)

[[section_overrides]]
heading = "Projects"
h2 = "project"

[bullets]
glyph = "•"
glyph_x = -2.77               # from the left margin
text_indent = 9.96

[table]
first_column_x = 5.98         # from the left margin
second_column_x = 98.89

[links]
email = "mailto:"
phone = "tel:"
linkedin = "https://"
github = "https://"

[first_page]
margins = { top = 72, bottom = 72, left = 72, right = 72 }
header_gap = 11.96            # last header baseline → body, added to the first block's spacing

[[first_page.header]]
center = { text = "{name}", style = "name" }

[[first_page.header]]
space_before = 6.88
left  = { text = "{title}", style = "label" }
right = { text = "{city}, {state}", style = "label" }

[[first_page.header]]
spread = [
  { text = "{email}", style = "link" }, { text = "|", style = "body" },
  { text = "{phone}", style = "link" }, { text = "|", style = "body" },
  { text = "{linkedin}", style = "link" }, { text = "|", style = "body" },
  { text = "{github}", style = "link" },
]

[later_pages]
margins = { top = 72, bottom = 72, left = 72, right = 72 }

[later_pages.running_header]
offset = 47.09                # baseline, measured from the top edge
left  = { text = "{name}", style = "running" }
right = { text = "{page}", style = "page_no" }
```

### Built-in `farmer-cover.toml` (measured from `farmer-samples/cover-letter.pdf`)

```toml
page_limit = 1
page_size = "letter"
top_skip = 9.96
link_color = "#0000ff"

[styles]
sender       = { size = 11.96, italic = true, small_caps = true }
sender_line  = { size = 9.96 }
body         = { family = "sans", size = 9.96, space_after = 5.98 }
line         = { family = "sans", size = 9.96 }
company      = { family = "sans", size = 9.96, bold = true }

[elements]
h1 = "body"
h2 = "body"
h3 = "body"
paragraph = "body"
bullet = "body"
table = "body"
table_first_column = "body"
table_header = "company"

[links]
email = "mailto:"
phone = "tel:"
linkedin = "https://"

[first_page]
margins = { top = 72, bottom = 72, left = 72, right = 72 }
header_gap = 5.98

[[first_page.header]]
right = { text = "{name}", style = "sender" }
[[first_page.header]]
right = { text = "{title}\n{email}\n{linkedin}\n{phone}", style = "sender_line" }
[[first_page.header]]
space_before = 2.13
left = { text = "{date}", style = "line" }
[[first_page.header]]
space_before = 11.96
left = { text = "{company}", style = "company" }
[[first_page.header]]
left = { text = "{company_address}", style = "line" }
[[first_page.header]]
space_before = 17.93
left = { text = "{salutation}", style = "line" }

[[closing]]
space_before = 23.90
left = { text = "{valediction}", style = "line" }
[[closing]]
space_before = 17.94
left = { text = "{name}\n{title}\n{email}\n{linkedin}\n{phone}", style = "line" }
```

**Other rules:**
- `later_pages` is optional. Without it, later pages use the `first_page` margins and have no
  running header.
- `[bullets]` and `[table]` are optional. Their defaults are `glyph_x = 0`, `text_indent = 12`,
  `first_column_x = 0`, and `second_column_x` = the widest first-column text plus 12.
- A style name that isn't defined, or a `{field}` the document doesn't have, is an error naming it.
- The built-in `resume` and `cover-letter` styles are `farmer-resume` and `farmer-cover`.
  `notes.toml` has no header rows and no `page_limit`.

## Lookup

Each file is searched for in these places, in order. Dictionaries are combined.

| File | Project (nearest ancestor) | User | Built-in |
|------|----------------------------|------|----------|
| Template | `.copyholder/templates/<style>.toml` | `<config>/templates/<style>.toml` | `assets/templates/` |
| Dictionary | `.copyholder/dictionary.txt` | `<config>/dictionary.txt` | — |

- `h1`–`h3` are relative: the document's shallowest heading level is `h1`.
- `<config>` is the platform config directory for `copyholder` (from `directories`).
- A dictionary file has one word per line. Blank lines and lines starting with `#` are ignored.
