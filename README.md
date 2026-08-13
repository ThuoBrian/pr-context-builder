# pr-context-builder

A Rust CLI that inspects a local git repository and produces a structured PR review context briefing. It can operate in two modes:

- **Gather-only mode** (default): extracts diff, changed files, commit history, file tree, and rule-based enrichment, then emits a JSON payload.
- **Briefing mode** (`--briefing`): sends the gathered context to an OpenAI-compatible LLM and emits the full PR Context Builder JSON briefing.

## Installation

```bash
cargo build --release
```

The binary is written to `target/release/pr-context-builder`.

## Usage

### Gather context from a commit range

```bash
pr-context-builder main..feature --repo /path/to/repo --pretty
```

### Inspect working-tree changes

```bash
pr-context-builder --repo /path/to/repo --pretty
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

### Generate the LLM briefing

```bash
pr-context-builder main..feature \
  --briefing \
  --api-key "$OPENAI_API_KEY" \
  --model gpt-4o-mini \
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
| `OPENAI_API_KEY` | `--api-key` | API key for LLM mode |
| `OPENAI_BASE_URL` | `--base-url` | Base URL for an OpenAI-compatible endpoint |

## Development

```bash
cargo test
cargo clippy
cargo fmt
```

## License

MIT
