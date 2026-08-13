# Plan: PR Context Builder — Rust CLI

## Objective
Build a command-line tool in Rust that inspects a local git repository and produces the structured PR review-context briefing defined by the PR Context Builder skill.

## Chosen constraints
- **Form factor**: CLI tool / script
- **Input gathering**: Inspect local git repo (diff, status, log, file tree)
- **Language**: Rust
- **Output**: structured JSON matching the PR Context Builder schema

## Architecture

```
pr-context-builder [OPTIONS] <target>
```

`<target>` can be:
- a branch name (compare branch..HEAD or branch..base)
- a commit range (`base..head`)
- `--stdin` to read a pre-computed unified diff

### Core modules

1. **cli** — argument parsing with `clap`.
2. **git** — local repo inspection via `git2`:
   - changed files (status/diff)
   - unified diff
   - recent commit history for affected files
   - file tree / module structure
   - branch metadata (author, title, description can be taken from CLI or latest commit)
3. **context** — in-memory model of all gathered inputs:
   - `PrMetadata`, `ChangedFile`, `DiffHunk`, `CommitInfo`, `RepoContext`
4. **analyzer** — rule-based enrichers:
   - detect file types and frameworks from extensions/imports
   - flag migrations, config changes, test coverage gaps
   - identify downstream consumers via simple import grep
5. **llm** — optional LLM call mode (reqwest + tokio) that sends the gathered context plus the PR Context Builder prompt and asks for the final JSON.
6. **output** — serialize the final briefing JSON.

### Modes of operation

- **gather-only** (default): outputs a `GatheredContext` JSON containing all local inputs.
- **briefing** (`--briefing`): gathers context, then calls an LLM to produce the final PR Context Builder JSON.

### External LLM integration

- Support an `--api-key` / `OPENAI_API_KEY` env var and `--model` flag.
- Default prompt loaded from `prompts/pr_context_builder.txt`.
- Structured output requested via JSON mode / response format.
- If no API key, tool exits with a clear message explaining gather-only mode.

## Key dependencies

- `clap` — CLI args
- `git2` — libgit2 bindings for local git inspection
- `serde` + `serde_json` — serialization
- `anyhow` — error handling
- `tokio` + `reqwest` — async HTTP for LLM calls
- `walkdir` — repository file tree
- `glob` / `regex` — file-type detection
- `tracing` — logging

## Phases of work

1. **Bootstrap** — initialize Cargo project, add dependencies, set up logging.
2. **Git context gatherer** — implement diff, status, log, and file-tree extraction.
3. **Context model** — define serializable structs and a builder API.
4. **Rule-based enricher** — detect frameworks, migrations, tests, and consumers.
5. **LLM mode** — add prompt loading, HTTP client, and JSON output parsing with retries.
6. **CLI wiring** — connect everything and add sensible defaults (base branch detection).
7. **Tests & fixtures** — unit tests with a mock git repo; sample input/output fixtures.
8. **Documentation** — README, usage examples, and prompt template reference.

## Open decisions

- LLM provider: default to OpenAI-compatible endpoint (configurable base URL).
- Downstream consumer detection: start with naive import/path matching; can be enhanced later.
- Should the tool also support reading PR metadata from a Markdown or JSON file? — yes, via `--metadata path.json`.

## Success criteria

- `cargo run -- --repo /path/to/repo main..feature` prints a valid JSON object.
- With `--briefing --api-key $KEY`, it prints the full PR Context Builder JSON.
- All changed files in the diff are listed with stats.
- Affected file commit history is included for the last 10 commits per changed file.
- Tests pass with `cargo test`.
