# Command Contract: `copyholder bank <DOCUMENT> [--yes]`

Config, consent, progress, retries and provider errors work as in Feature 3
([contracts/cli.md](../../003-review-patch/contracts/cli.md)). Only the differences are listed
here.

## Consent preview (stderr)

```text
bank will send to ollama (qwen3.8:27b-mlx):
  3 candidate lines from corge-systems/senior-backend-engineer/resume.markdown    0.4 KB
  bank/ (6 files)                                                                 2.9 KB
send? [y/N]
```

## Output (stdout)

```text
observations:
  The document's second bullet rewords a bank bullet; the profile line is new.
changes:
  1. bank/bullets.markdown: rewrite, from line 20
  2. bank/profiles.markdown: new, from line 14
  3. bank/bullets.markdown: new under "Corge Systems" (new heading), from line 22
dropped:
  - line 23: contains NEVER USE item "Kubernetes" (bank/profiles.markdown)
  - line 24: "Kafka" is only in the job description
  - line 25: near-duplicate of "- Mentored four engineers through their first on-call rotations."; mark it a rewrite
wrote resume.bank.patch (3 changes)
  view:  copyholder view corge-systems/senior-backend-engineer/resume.bank.patch
  apply: copyholder apply -C . corge-systems/senior-backend-engineer/resume.bank.patch
```

- `-C` names the workspace root, relative to the current folder (`.` when run from the root).
- Without candidates, or with no change kept, the last line is `nothing to bank`. The other
  sections still print when they have content.

## Patch notes

```text
copyholder bank of corge-systems/senior-backend-engineer/resume.markdown: ollama qwen3.8:27b-mlx
1. bank/bullets.markdown line 3: rewrite, from document line 20 ("<the quoted line>"). Reason: …
2. bank/profiles.markdown line 4: new under "Backend" (new heading), from document line 14 ("…"). Reason: …
```

Then a blank line, then one unified diff per changed file (`--- a/bank/bullets.markdown`).

## Errors (stderr, exit 1)

These are as in `review`:

- not inside a workspace, or the bank is missing;
- no `jd.markdown`, which also covers a document outside an application folder;
- config, consent, network, provider and unusable-answer errors.

| New case | Message | help |
|----------|---------|------|
| the patch fails its check | the existing `PatchCheck` error | this is a bug in copyholder; please report it |
