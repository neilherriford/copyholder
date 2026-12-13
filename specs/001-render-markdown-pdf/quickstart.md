# Quickstart: Validate Render Markdown to PDF

**Gate (constitution):**

```sh
CARGO_BUILD_WARNINGS=deny cargo clippy --all-targets --all-features
cargo test --all-targets --all-features
cargo test --release --all-targets --all-features   # runs the SC-005 timing check
cargo llvm-cov --summary-only   # coverage must not drop
```

**Manual checks, one per user story.** Run `cargo install --path .`, copy `samples/` to a
scratch folder with `cp -R samples/. <dir>` (this includes `.copyholder/dictionary.txt`, so the lorem
ipsum text raises no warnings), and run the commands from there.

| Story | Command | Expect |
|-------|---------|--------|
| 1 | `copyholder render resume.md` | `resume.pdf` is written, within 1 page; `shasum resume.md` is unchanged |
| 1 | `copyholder render resume-farmer.md` | meets SC-006 (checked by a test) |
| 1 | `copyholder render cover-letter-farmer.md` | meets SC-006; email, LinkedIn and phone are clickable |
| 2 | `pdftotext resume.pdf - \| grep -i rust` | every keyword is found |
| 3 | Add lines until over the limit, then render | `over the page limit by N lines`, exit 1, old PDF hash unchanged |
| 4 | Misspell a word, render; add it to `.copyholder/dictionary.txt`, render again | warning with its line, then no warning |
| 5 | Render twice | second run prints `up to date`; PDF modified time unchanged |
| 6 | Add a fenced code block and render | error naming the line, exit 1 |

**Determinism:** delete the cache entry, render twice, and compare the two PDFs with `cmp`. They
must be byte-identical.
