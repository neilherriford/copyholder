# CLI Contract: `review`

The error block and the exit codes follow the
[Feature 1 contract](../../001-render-markdown-pdf/contracts/cli.md).

```text
copyholder review <DOCUMENT> [--yes]
```

`--yes` records consent for this workspace, provider and model without asking.

```text
copyholder sample <DIR>
```

This creates the fake baseline workspace in `<DIR>`, which is created if missing. It never
overwrites anything, and its output looks like `init`'s. The files are:

```text
<DIR>/EXPECTED.markdown
<DIR>/bank/…                                    (the eight bank files, filled in)
<DIR>/corge-systems/senior-backend-engineer/
    resume.markdown  jd.markdown  about.markdown  coverletter.markdown (empty)
```

## Config (`config.toml`)

It is looked up in the nearest `.copyholder/` folder, then in the user config folder.

```toml
[review]
provider = "anthropic"             # or "ollama"
model = "claude-opus-5-5"
api_key_env = "ANTHROPIC_API_KEY"  # anthropic only; the variable's name, never the key
effort = "high"                    # anthropic only: low | medium | high | xhigh | max
# url = "http://localhost:11434"   # ollama only (default shown)
# context = 16384                  # ollama only: the context window to request
# max_input = 900000               # anthropic only: input token limit
# timeout_secs = 600
```

## Setup at `init`

`init` writes this file to `.copyholder/config.toml` when there isn't one already.

- **On a terminal**, it asks the questions below on stderr. Pressing Enter accepts the default,
  and each question is asked at most three times. If none of the answers is usable, it writes the
  template instead.
  1. The provider (`ollama` by default).
  2. For Ollama: the server URL, then a model chosen from the server's `/api/tags` list (by
     number or name), then the context window.
  3. For Anthropic: the model, the *name* of the environment variable holding the key (an answer
     starting with `sk-` is refused as a key), and the effort.
- **Without a terminal**, it writes the example above with every line commented out.

Only keys that differ from their defaults are written. Setup never sends anything to Anthropic.

## Consent preview (stderr)

```text
review will send to anthropic (claude-opus-5-5):
  acme/staff-engineer/resume.markdown        4.1 KB
  acme/staff-engineer/jd.markdown            2.3 KB
  acme/staff-engineer/about.markdown         0.6 KB
  bank/ (8 files)                            9.8 KB
send? [y/N]
```

## Output (stdout)

```text
observations:
  The job stresses distributed systems; the resume mentions them only once.
actions:
  Move the Qux Corp entry above Bar Inc.
changes:
  1. line 14: source bullets.markdown:7
  2. line 31: source jd.markdown:4  [reworded bank item]
dropped:
  - line 22: contains NEVER USE item "Kubernetes" (bank/profiles.markdown)
  - line 40: "40%" is in neither the bank nor the document
  - line 45: "Kafka" is in neither the bank nor the document
  - line 51: unsourced
wrote resume.review.patch (2 changes); apply with: git apply resume.review.patch
```

Feature 4 replaced this last line with `view`/`apply` commands
([its contract](../../004-view-apply/contracts/cli.md)).

When no change survives the checks, the last line is `no changes to suggest` and no file is
written.

## Patch notes (before the first `---`)

```text
copyholder review of resume.markdown: anthropic claude-opus-5-5
1. line 14, source bullets.markdown:7. Reason: …
2. line 31, source jd.markdown:4, reworded bank item. Reason: …
```

## Errors (exit 1)

| Case | Spec |
|------|------|
| No config, with an example config in the help | Edge Cases |
| `api_key` written in the config, or `api_key_env` naming an unset variable | FR-004 |
| `jd.markdown` missing or empty; no bank | Edge Cases |
| No consent, or no terminal to ask on (help: `--yes`) | FR-011 |
| Input too large (gives the estimated size and the limit), or a local model read less than was sent | Edge Cases |
| Network failure, rate limit after retries, provider error, refusal | Edge Cases |
| Unusable answer after one retry | Edge Cases |
| The patch fails the apply check (Feature 4: copyholder's own apply; the `git` error is gone) | FR-009 |
