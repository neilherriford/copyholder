# Contract: Model Answer

The answer is a JSON object. Both providers are made to follow this schema; every object has
`additionalProperties: false`, and every field is required.

```json
{
  "observations": ["string"],
  "actions": ["string"],
  "changes": [
    {
      "find": "string: one or more whole lines copied exactly from the document",
      "replace": "string: the new lines; empty deletes",
      "reason": "string",
      "source": {
        "kind": "bank | work_history | job | notes | document | none",
        "file": "string: the source's file name, e.g. bullets.markdown; empty for none",
        "quote": "string: the exact text relied on; empty for none"
      }
    }
  ]
}
```

## What copyholder does with each change

The first failing rule decides.

| Rule | Result | Spec |
|------|--------|------|
| `find` is not whole lines, isn't in the document, or occurs more than once | dropped: "doesn't match the document" | FR-009 |
| overlaps an earlier change | dropped: "overlaps another change" | FR-009 |
| an added line contains a NEVER USE item (whole word, ignoring case) | dropped, naming the item | FR-007 |
| `kind` is `none`, or `quote` isn't in `file` (whitespace-normalised) | dropped: "unsourced" | FR-005 |
| an added token with a digit appears in neither the bank nor the document | dropped, naming the token | FR-006 |
| an added capitalised word, not first in its sentence, list item or heading, appears in neither the bank, the document nor the application's folder names (ignoring case) | dropped, naming the word | FR-006 |

For the two FR-006 rules the job description and company notes are not sources. Tokens are
defined in [research.md](../research.md) "Checks run in code".
| `kind` is `bank` and no added line contains `quote` word for word | kept, flagged `reworded bank item` | FR-008 |

A change that passes every rule is kept unflagged. Its source is shown as `file:line`, where the
line is the first line of the quote.
