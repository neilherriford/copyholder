# Quickstart: Fit a Document to Its Page Limit

**Automated:** `cargo test --all-targets`. It measures and checks cuts with real layouts and
canned answers through the fake `Transport`. A command-line run uses the local fake Ollama
server. Patches are also checked with `git apply --check` (SC-002), and rendering the patched
copy must give no page-limit error (SC-003).

**Manual**, against a real model, in a scratch folder made with `copyholder sample .`. Let
`A=corge-systems/senior-backend-engineer`, and use the config from the Feature 3
[quickstart](../003-review-patch/quickstart.md).

| Step | Command | Expect |
|------|---------|--------|
| 1 | `copyholder fit $A/resume.markdown` | `already fits`; nothing sent |
| 2 | Lengthen `$A/resume.markdown` by pasting its Qux Corp bullets twice, then `copyholder render` it | `over the page limit by N lines` |
| 3 | `copyholder fit $A/resume.markdown` | `before:` gives the same N as step 2; cuts kept and dropped; `resume.fit.patch` |
| 4 | Apply the printed `apply:` command to a copy, then render the copy | no page-limit error (SC-003), or `fit` exited 1 saying how many lines remain |
| 5 | `cmp` the document with a copy taken before step 3 | identical (SC-001) |
| 6 | Add `[[keep_on_page]]` with `heading = "Experience"`, `child = 1`, `page = 1` to a project template override, then run step 3 again | the rule is checked; a missing heading gives a warning |
| 7 | Add `## Shortening patterns` with a row `\| in order to \| to \| 1 \|` to `bank/bullets.markdown`, and put "in order to" in a bullet | the preview lists the patterns; a cut using `to` is kept, not dropped as a new word |
