# Extension Plan: GitHub API + Ollama

## Objective
Extend `pr-context-builder` so it can:
1. Fetch PR inputs from the GitHub API (metadata, changed files, diff) given a PR URL or `owner/repo/number`.
2. Use a local Ollama instance for LLM inference instead of an OpenAI-compatible remote API.

## GitHub API integration

### New CLI args
- `--github-pr <URL-or-SPEC>` — e.g. `https://github.com/owner/repo/pull/123` or `owner/repo/123`
- `--github-token <TOKEN>` / `GITHUB_TOKEN` env var

### New module: `src/github.rs`
- Parse `--github-pr` into `(owner, repo, pr_number)`.
- Use `reqwest` with optional `Authorization: Bearer <token>`.
- Fetch:
  - `GET /repos/{owner}/{repo}/pulls/{number}` → title, body, author, base/head refs, linked issues
  - `GET /repos/{owner}/{repo}/pulls/{number}/files` → changed files with stats
  - `GET /repos/{owner}/{repo}/pulls/{number}` with `Accept: application/vnd.github.diff` → raw diff patch
  - `GET /repos/{owner}/{repo}/pulls/{number}/commits` → recent commits
- Populate `GatheredContext` with the above.

### Behavior when both `--github-pr` and `--repo` are given
- GitHub provides metadata, diff, changed files, and PR commits.
- Local repo (`--repo`) supplements with:
  - file tree
  - dependency files / README summary
  - per-file commit history via `git::file_history`
- If `--repo` is omitted, downstream-consumer detection and file-tree enrichment are skipped or degraded.

## Ollama integration

### New CLI args
- `--ollama` — enable Ollama mode
- `--ollama-url` — default `http://localhost:11434`
- `--ollama-model` — default `llama3.1` (configurable)

### New module or LLM abstraction
- Introduce a trait `LlmBackend` with method `generate(system, payload) -> Result<Briefing>`.
- Implement `OpenAiClient` (existing logic moved/refactored) and `OllamaClient`.
- `OllamaClient` calls `POST /api/chat` with Ollama native format:
  ```json
  {
    "model": "llama3.1",
    "messages": [...],
    "format": "json",
    "stream": false,
  }
  ```
- Parse response `message.content` as JSON and deserialize to `Briefing`.

### Default behavior
- If `--ollama` is passed, use Ollama backend.
- If `--api-key` is passed, use OpenAI backend.
- If `--briefing` is passed with neither, error: "specify --ollama or --api-key".
- Keep `--model` and `--base-url` working for OpenAI; add `--ollama-model` and `--ollama-url` for Ollama.

## Refactoring

1. Split `src/llm.rs` into:
   - `src/llm/mod.rs` — `LlmBackend` trait and dispatcher
   - `src/llm/openai.rs` — OpenAI-compatible client
   - `src/llm/ollama.rs` — Ollama client
2. Add `src/github.rs`.
3. Update `src/cli.rs` with new flags.
4. Update `src/main.rs`:
   - Decide data source: GitHub, local git range, working tree, or stdin.
   - Decide LLM backend: Ollama or OpenAI.
   - Build and dispatch the payload.
5. Add tests for GitHub URL parsing and Ollama request serialization.

## Dependencies
- No new crates required; `reqwest` and `serde` already present.

## Success criteria
- `pr-context-builder --github-pr owner/repo/123 --briefing --ollama --pretty` works without needing an OpenAI key.
- `pr-context-builder --github-pr owner/repo/123 --repo /path/to/local/repo --briefing --ollama --pretty` supplements GitHub data with local repo context.
- Existing OpenAI flow continues to work unchanged.
- All tests pass; `cargo clippy -- -D warnings` is clean.
