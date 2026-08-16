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

### Windows (PowerShell)

`pr-context.ps1` provides the same interactive flow natively for Windows PowerShell (no Git Bash/WSL required):

```powershell
.\pr-context.ps1
```

Example with a piped diff:

```powershell
git diff main..feature | .\pr-context.ps1
```

Notes:
- Secrets (API key, GitHub token) are passed only to the child process's environment, never set in your PowerShell session's `$env:`.
- If you downloaded rather than cloned this file, Windows may block it as coming from the internet: run `Unblock-File .\pr-context.ps1` first. If your execution policy blocks unsigned scripts, run it with `Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -File .\pr-context.ps1`.
- **A native Windows build requires a C/C++ toolchain**, since the `git2` dependency compiles libgit2 from source. If `cargo build --release` fails with a `link.exe`-related error, install either:
  - [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the "Desktop development with C++" workload (for the default `x86_64-pc-windows-msvc` target), or
  - mingw-w64 plus `rustup default stable-x86_64-pc-windows-gnu` (for the GNU target).

  Without either, you can still build and use the tool inside WSL (`wsl --install`, then `cargo build --release` there) — but a WSL build produces a Linux binary that only runs from within WSL, not from `pr-context.ps1` or `pr-context.sh` run natively on Windows.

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

Make sure Ollama is running and the model is pulled, e.g.:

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
