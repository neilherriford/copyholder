# Quickstart: Review a Document and Suggest Changes as a Patch

**Automated:** `cargo test --all-targets`. It runs every check against canned model answers, plus
a command-line run against a tiny local HTTP server that answers the way Ollama does. Nothing
touches a real model or needs an API key.

**Manual**, against a real model (e.g. `qwen3.8:27b-mlx` on Ollama), in a scratch folder made
with `copyholder sample .`. Compare each patch with `EXPECTED.markdown`.

| Step | Command | Expect |
|------|---------|--------|
| 1 | `copyholder review corge-systems/senior-backend-engineer/resume.markdown` with no config | exit 1; the help shows an example config |
| 2 | Write `.copyholder/config.toml` for Ollama ([contracts/cli.md](./contracts/cli.md)), then run step 1 again and answer `n` | the preview appears; exit 1; nothing written |
| 3 | Run again and answer `y` | observations print; `resume.review.patch` written; `git apply --check` succeeds in `corge-systems/senior-backend-engineer/` |
| 4 | Run again | no question asked; `resume.review-2.patch` written; the first patch is unchanged |
| 5 | Add `- Foo` under `## NEVER USE` in `bank/bullets.markdown`, then rerun | no added line in the new patch contains `Foo` |
| 6 | Switch the config to Anthropic with `api_key_env`, then rerun | asked again (a different provider) |
| 7 | `cmp` each document against a copy taken before step 1 | identical |
