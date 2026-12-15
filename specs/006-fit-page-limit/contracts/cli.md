# Command Contract: `copyholder fit <DOCUMENT> [--yes]`

Config, consent, progress, retries and provider errors work as in Feature 3
([contracts/cli.md](../../003-review-patch/contracts/cli.md)). The model's answer is Feature 3's
`changes` (find, replace, reason) plus `observations`, with no sources
([model-answer.md](../../003-review-patch/contracts/model-answer.md)). Only the differences are
listed here.

## Output (stdout)

```text
before: 3 lines over the 2-page limit; 4 short last lines (lines 21, 25, 33, 40); "Qux Corp" (Experience, child 1) ends on page 2, not 1
observations:
  The profile and two Qux Corp bullets have long phrasing.
changes:
  1. line 14: saves 1 line
  2. line 21: saves 1 line (fixes a short last line)
  3. line 22: saves 1 line with changes 3–4
  4. line 25: saves 1 line with changes 3–4
dropped:
  - line 18: "Kubernetes" isn't in the line it replaces
  - line 30: removes a whole item
  - line 33: saves no line
after: fits in 2 pages; 1 short last line (line 40)
wrote resume.fit.patch (4 changes)
  view:  copyholder view qux/eng/resume.fit.patch
  apply: copyholder apply -C qux/eng qux/eng/resume.fit.patch
```

- With nothing wrong, the only line is `already fits`, and nothing is sent. With only problems
  cuts can't fix (a section too long for one page), the `before:` line is followed by
  `nothing cuts can fix`.
- With no change kept, the last line is `no cuts helped`.
- A skipped rule prints a warning on stderr:
  `warning: keep-on-page heading "Projects" isn't in the document`.

## Patch notes

```text
copyholder fit of resume.markdown: ollama qwen3.8:27b-mlx
1. line 14: saves 1 line. Reason: …
3. line 22: saves 1 line with changes 3–4. Reason: …
```

## Template setting

`[[keep_on_page]]`, with `heading`, `child` (optional) and `page` ([research R3](../research.md)).
A rule with `page = 0` or `child = 0` is a template error, reported as other template errors are.

## Errors (stderr)

| Case | Exit | Message | help |
|------|------|---------|------|
| still over after the last round | 1 | `<file> is still over the page limit by N lines after fitting` | apply the patch, then cut by hand or run fit again; the patch keeps the cuts that helped |

Everything else is as in `render` (document and template errors) and `review` (config, consent,
network, provider).
