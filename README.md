# pr-context-builder

A Rust CLI that builds a structured PR review context briefing from either:

- a local git repository (commit range or working tree), or
- a GitHub pull request.

It can operate in two modes:

- **Gather-only mode** (default): extracts diff, changed files, commit history, file tree, and rule-based enrichment, then emits a JSON payload.
- **Briefing mode** (`--briefing`): sends the gathered context to an LLM and emits the full PR Context Builder JSON briefing.

LLM backends supported:

- **OpenAI-compatible** remote APIs (`--api-key`)
- **Ollama** running locally (`--ollama`)

## Installation

```bash
cargo build --release
```

The binary is written to `target/release/pr-context-builder`.

## Interactive wrapper script

`pr-context.sh` provides a friendly terminal UI that prompts you through data source selection, optional metadata, and LLM backend choice. It reads prompts from the terminal so stdin remains free for piped diffs.

```bash
./pr-context.sh
```

Example with a piped diff:

```bash
git diff main..feature | ./pr-context.sh
```

The script auto-builds the release binary if needed.

## Usage

### Local git: gather context from a commit range

```bash
pr-context-builder main..feature --repo /path/to/repo --pretty
```

### Local git: inspect working-tree changes

```bash
pr-context-builder --repo /path/to/repo --pretty
```

### GitHub PR: gather context

```bash
pr-context-builder \
  --github-pr https://github.com/owner/repo/pull/123 \
  --github-token "$GITHUB_TOKEN" \
  --pretty
```

You can also use a compact spec:

```bash
pr-context-builder --github-pr owner/repo/123 --pretty
```

Combining GitHub data with a local repo improves enrichment (file tree, dependency detection, per-file history):

```bash
pr-context-builder \
  --github-pr owner/repo/123 \
  --github-token "$GITHUB_TOKEN" \
  --repo /path/to/local/repo \
  --pretty
```

### Provide PR metadata inline

```bash
pr-context-builder main..feature \
  --title "Add user authentication" \
  --author "alice" \
  --description "Adds login/logout and session handling."
```

### Provide PR metadata from a JSON file

```json
{
  "title": "Add user authentication",
  "description": "Adds login/logout and session handling.",
  "author": "alice",
  "source_branch": "feature/auth",
  "target_branch": "main",
  "linked_issues": ["#42"]
}
```

```bash
pr-context-builder main..feature --metadata pr-metadata.json
```

### Generate the LLM briefing with OpenAI

```bash
pr-context-builder main..feature \
  --briefing \
  --api-key "$OPENAI_API_KEY" \
  --model gpt-4o-mini \
  --pretty
```

### Generate the LLM briefing with local Ollama

Make sure Ollama is running and the model is pulled. Smaller local models (≤3B parameters) often struggle to follow the structured JSON schema, so prefer a capable instruction-tuned model such as `llama3.1`, `qwen2.5`, or a cloud-hosted model exposed through Ollama.

```bash
ollama pull llama3.1
ollama serve
```

Then run:

```bash
pr-context-builder main..feature \
  --briefing \
  --ollama \
  --ollama-model llama3.1 \
  --pretty
```

### Choose a prompt tuned for your model

The built-in `default` prompt works well with strong general-purpose models. For smaller or locally-hosted models, use the concise `local` prompt to reduce schema drift:

```bash
pr-context-builder main..feature \
  --briefing \
  --ollama \
  --ollama-model llama3.1 \
  --prompt local \
  --pretty
```

### Read a diff from stdin

```bash
git diff main..feature | pr-context-builder --stdin --pretty
```

## Output format

### Gather-only mode

```json
{
  "gathered": {
    "metadata": { ... },
    "repo": { ... },
    "changed_files": [ ... ],
    "raw_diff": "...",
    "recent_commits": [ ... ]
  },
  "enriched": {
    "languages": ["Rust"],
    "frameworks": ["Cargo/Rust"],
    "has_migrations": false,
    "migration_files": [],
    "has_config_changes": false,
    "config_files": [],
    "untested_files": [],
    "test_files": [],
    "downstream_consumers": [],
    "sensitive_keywords_found": []
  }
}
```

### Briefing mode

The tool emits the JSON object described in `prompts/pr_context_builder.txt`, containing `pr_summary`, `technical_context`, `cross_file_impacts`, `historical_patterns`, `security_and_compliance`, `review_focus_areas`, and `context_quality`.

## Configuration

| Environment variable | CLI flag | Description |
|---|---|---|
| `OPENAI_API_KEY` | `--api-key` | API key for OpenAI-compatible LLM mode |
| `OPENAI_BASE_URL` | `--base-url` | Base URL for an OpenAI-compatible endpoint |
| `GITHUB_TOKEN` | `--github-token` | GitHub personal access token for private PRs and higher rate limits |
| `OLLAMA_URL` | `--ollama-url` | Ollama server URL (default `http://localhost:11434`) |

## Development

```bash
cargo test
cargo clippy -- -D warnings
cargo fmt
```

## License

MIT

<!-- TEST PR: this line was added to demonstrate pr-context-builder -->
