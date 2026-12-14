# CLI Contract: `init` and `start`

The error block and the exit codes follow the
[Feature 1 contract](../../001-render-markdown-pdf/contracts/cli.md).

```text
copyholder init
copyholder start <COMPANY> <POSITION>
```

## Output (stdout)

Sections with nothing to list are left out.

```text
created:
  acme/staff-engineer/
  acme/staff-engineer/resume.markdown
  acme/staff-engineer/jd.markdown
skipped (already existed):
  acme/
next:
  paste the job description into acme/staff-engineer/jd.markdown
```

Next steps:

| Command | Next steps |
|---------|------------|
| `init` | Write your resume in `bank/resume.markdown`. Run `copyholder start <company> <position>`. |
| `start` | Paste the job description into `<app>/jd.markdown`. Note what you know about the company in `<app>/about.markdown`. Run `copyholder render <app>/resume.markdown`, or, while the bank resume is empty, write your resume in `<app>/resume.markdown`. |
| `init`, outside git | `git init` (FR-010) |
| `init`, config written | Whatever setup left to do: `ollama pull <model>` for a model that isn't installed, `export <VAR>=<your key>` when the key's variable is unset, or "choose a model" for the template (FR-011) |

## Bank file content

Every bank file except the resume holds exactly this, with its title:

```markdown
# Bullets

## NEVER USE
```

Titles: Bullets, Letter Paragraphs, Profiles, Email Templates, Work History, Questions to Ask,
Questions Asked.

## Errors (exit 1)

| Case | Spec |
|------|------|
| `<COMPANY>` or `<POSITION>` has no letters or digits | FR-006 |
| Company name becomes `bank` | FR-006 |
| No `bank/resume.markdown` (help: run `copyholder init`) | FR-007 |
| A file or folder can't be created (the files already created are listed first) | Edge Cases |
