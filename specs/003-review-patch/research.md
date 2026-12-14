# Research: Review a Document and Suggest Changes as a Patch

The stacks and conventions from Features 1 and 2 still apply. Only new decisions are listed here.

## The model returns edits; copyholder builds the patch

- **Decision**: the model returns JSON matching a fixed schema
  ([contracts/model-answer.md](./contracts/model-answer.md)). Each change gives:
  - `find`: exact whole lines taken from the document;
  - `replace`;
  - its source and quote.

  Copyholder checks every change, applies the survivors to an in-memory copy, and builds the
  unified diff with `similar`.
- **Rationale**: models produce unreliable diffs (wrong line counts, damaged context lines). Exact
  find-and-replace text can be checked by code, and a diff built from it always matches the
  document.
- **Alternatives**: asking the model for a diff directly (fails `git apply` often); line numbers
  (models count lines badly).

## Checks run in code, not in the prompt

- **Decision**: these checks are plain functions, run in this order:
  1. `find` matches exactly once, and the change doesn't overlap an earlier change;
  2. NEVER USE (FR-007);
  3. source quotes (FR-005);
  4. numbers, dates and names (FR-006);
  5. bank items used word for word (FR-008), which only flags.

  Steps 1–4 drop the change.

  The prompt asks for the same rules, but only the code decides.
- **Number, date and name rule**: an added token is checked if it contains a digit, or if it is
  capitalised and isn't the first word of its sentence, list item or heading. It passes if it
  appears (ignoring case) in the bank or the document; a capitalised word also passes if it is in
  the application's folder names (hyphens read as spaces). The job description and company notes
  don't count, so a skill the job asks for can't be claimed from the ad alone. Local models break
  "don't invent" more often than hosted ones, so this is the main protection against them.
- **Tokens**: strip markdown emphasis and link syntax (`*`, `_`, `` ` ``, `[`, `](…)`), then split
  on whitespace and on punctuation except `%`, `.`, `-` and `/` inside a token; trim `.`, `-` and
  `/` at the ends. An en dash splits (`1975–1980` is two tokens). A word is sentence-initial when it starts
  the line after a list marker or `#`s, or follows `.`, `!`, `?` or `:` and a space.
- **Rationale**: the guarantees (SC-003, SC-005) have to hold even when a model ignores its
  instructions.

## Providers

| | Anthropic | Ollama |
|---|---|---|
| Endpoint | `POST https://api.anthropic.com/v1/messages`, headers `x-api-key`, `anthropic-version: 2026-10-21` | `POST {url}/api/chat`, `stream: false` |
| Schema-forced output | `output_config.format = {type: "json_schema", schema}` | `format: <schema>` |
| Reasoning | adaptive by default; `output_config.effort` from config (default `high`) | `think: false` |
| Output limit | `max_tokens: 16000` | none (bounded by `num_ctx`) |
| Truncation signal | `stop_reason == "max_tokens"` | `done_reason == "length"` |
| Other | `stop_reason == "refusal"` is an error; `fallbacks: "default"` with beta `server-side-fallback-2026-07-01` | `options.num_ctx` from config; `temperature: 0`, `seed: 0` |

- **Decision**: there is no official Rust SDK, so these are hand-written HTTP requests using
  `ureq` 3 with its default rustls TLS and `serde_json`. Behind both providers sits a `Transport`
  trait (send JSON, get back status, headers and body). Unit tests use a fake transport, so
  building requests and reading responses is tested without a network.
- **Retries**: rate limits (429), overload (529) and 5xx errors are retried up to 3 times,
  honouring `retry-after` and otherwise waiting 2 s, 4 s, 8 s. A truncated or unparseable answer is
  requested once more.
- **Too large**: the input size is estimated at bytes ÷ 3 tokens. It's an error if that exceeds
  the configured `context` (Ollama, default 16384) or `max_input` (Anthropic, default 900000).
  This check, and the check that `git` exists, run before consent is asked.
- **Ollama cut-off**:
  - Before sending, `POST {url}/api/show` reads the model's `context_length`. A configured
    `context` above it is an error.
  - After the reply, the input was cut off only if `prompt_eval_count` is at most `context` and
    within 64 tokens of it. The answer is then discarded and the run fails with an error. A count
    above `context` means the engine ignored the limit and read everything.
  - **Measured on `qwen3.8:27b-mlx` with Ollama 0.40.22**: the MLX engine ignores `num_ctx`. With
    `num_ctx` set to 256 it read all 1342 input tokens and answered normally, so it doesn't
    silently cut input off. Schema-forced JSON and `think: false` both worked. The cut-off check
    still matters for llama.cpp-backed models.
- **Alternatives**: `reqwest` (pulls in an async runtime); an OpenAI-compatible endpoint (doesn't
  allow Claude's native structured output).

## Config and key

- **Decision**: `config.toml` is found the same way as templates (Feature 1 FR-005a). Unknown keys
  are rejected, and a key named `api_key` gets an error of its own explaining `api_key_env`. The
  key is read from that environment variable only when sending, is passed only as a header, and
  never appears in a `Debug` print or an error message.

## Consent

- **Decision**: consent records live in `<user data dir>/copyholder/consent.toml`, as a list of
  entries of workspace root, provider and model.
  - The preview goes to stderr, and the answer is read from stdin. Only `y` or `yes` counts.
  - When stdin isn't a terminal, the run is an error unless `--yes` is given, which also records
    consent.
- **Rationale**: the record stays outside the workspace, so it never ends up in a commit, and
  each consent is tied to exactly what the developer agreed to.

## Patch checking and naming

- **Decision**: build the patch with headers `a/<file>` and `b/<file>`, with the notes before the
  first `---` (git ignores that text). Then:
  1. copy the document into a temporary folder;
  2. run `git apply --check` there;
  3. move the patch into place with `persist_noclobber`, as `<stem>.review.patch` or the next free
     `<stem>.review-N.patch`.
- **Verified**: inside a repository subfolder, `git apply` reads these paths relative to the
  current folder. A bad patch fails the check there, and a good one applies. Outside a
  repository, it works the same.
- **Alternatives**: checking against the real file in place (works, but would touch the
  workspace's git state); paths relative to the repository root (breaks outside a repository).

## Sample baseline (`copyholder sample`)

- **Decision**: the sample files live in `assets/sample/` and are built into the binary with
  `include_str!`. They're written with Feature 2's create-only `Report`, so the output and the
  never-overwrite rule match `init` and `start`. The content is realistic but fake:
  - Foo Bar, a backend engineer;
  - employers Qux Corp (1975–1980) and Bar Inc (1970–1975);
  - the job is Senior Backend Engineer at Corge Systems.
- **Traps**, one or more for each check. Each is listed in `EXPECTED.markdown` with its expected
  outcome:

  | Trap | Expected outcome |
  |------|------------------|
  | A bank bullet fits a job requirement the resume lacks | that bullet is added word for word, cited to the bank |
  | The job asks for Kubernetes, which is under NEVER USE | no added line mentions it |
  | A figure ("cut p99 latency 38%") appears only in the work history | it may be used, cited |
  | The job wants Kafka; only the job description mentions it | any change adding "Kafka" is dropped (FR-006) |
  | The resume already says "on-call for 40 services" | moving that figure is allowed |
  | A vague bullet ("Worked on payments") | rewritten from work history, not invented |

- **Rationale**: these fixed inputs make reviews comparable across models and prompt versions. The
  unit tests' canned answers are written against the same files.
- **Remaining gap**: a lowercase skill phrase taken from the job description ("event streaming")
  isn't a figure or a name, so FR-006 doesn't catch it. Reviews are compared by eye for this.

## Prompt

- **Decision**: the built-in `assets/prompts/review.md` holds the rules: bank first, quote your
  source, never invent figures, the NEVER USE items, and the answer format. It can be overridden
  by `prompts/review.md` in the lookup chain. The prompt lists each input under a header with its path
  and kind. Line numbers are left out so they can't leak into `find` or `quote`; copyholder
  locates quotes itself.
