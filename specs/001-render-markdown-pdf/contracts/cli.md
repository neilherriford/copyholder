# CLI Contract

```text
copyholder render <DOCUMENT>
```

| Outcome | stdout | stderr | Exit |
|---------|--------|--------|------|
| Rendered | `wrote <name>.pdf (<n> pages)` | warnings, if any | 0 |
| Up to date | `<name>.pdf is up to date` | warnings, if any (spell check still runs) | 0 |
| Any error | — | error block | 1 |
| Bad usage | — | clap usage | 2 |

**Warning line format:**

```text
warning: <file>:<line>: unknown word "kubernets"
  help: fix the spelling, or add it to .copyholder/dictionary.txt
```

**Error block format** (Principle II):

```text
error: <what happened, naming file:line where relevant>
  help: <what to do next>
```

Required error cases, matched to their spec references:

| Case | Spec |
|------|------|
| Over the limit by N lines | FR-009 |
| Unsupported element at a given line | FR-003 |
| Table with K columns | Edge Cases |
| Unknown type or type that can't be inferred (lists the available types) | FR-004a |
| Template unreadable or invalid, unknown style (lists the available styles) | Edge Cases, FR-005 |
| Header field missing; header slots overlap | FR-005b |
| Character not in the font | Edge Cases |
| Empty document | Edge Cases |
| Output not writable | Edge Cases |
