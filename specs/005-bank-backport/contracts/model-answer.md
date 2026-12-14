# Model Answer Contract: `bank`

The model's answer is sent as a JSON schema (structured output), as in Feature 3
([model-answer.md](../../003-review-patch/contracts/model-answer.md)).

```json
{
  "observations": ["…"],
  "changes": [
    {
      "file": "bullets",
      "heading": "Qux Corp",
      "kind": "rewrite",
      "replaces": "- Mentored engineers.",
      "line": "- Mentored four engineers through their first on-call rotations.",
      "candidate": 22,
      "quote": "Mentored four engineers through their first on-call rotations.",
      "reason": "the document's wording is more specific"
    }
  ]
}
```

| Field | Rule |
|-------|------|
| `file` | one of `bullets`, `profiles`, `letter_paragraphs`, `email_templates`, `work_history` |
| `heading` | the heading text, without the `#`s; `""` for the top section |
| `kind` | `new` or `rewrite` |
| `replaces` | for a rewrite, an existing line of that file, copied exactly; otherwise `""` |
| `line` | one markdown line, in the target file's style (e.g. `- ` for list items) |
| `candidate` | the document line number shown with the candidate |
| `quote` | the candidate's text, copied |

The checks run in the order of research R5.
