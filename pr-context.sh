#!/usr/bin/env bash
set -euo pipefail

# pr-context.sh — friendly interactive wrapper for pr-context-builder
#
# Reads all prompts from /dev/tty so that stdin remains available for
# piped diffs when using the "stdin" data source.
# All status / UI messages go to stderr so stdout is pure JSON.

# Resolve the script's real directory, even if invoked via a symlink.
SCRIPT_SOURCE="${BASH_SOURCE[0]}"
while [[ -L "$SCRIPT_SOURCE" ]]; do
    SCRIPT_SOURCE="$(readlink "$SCRIPT_SOURCE")"
done
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_SOURCE")" && pwd)"
BINARY="${SCRIPT_DIR}/target/release/pr-context-builder"

if [[ ! -x "$BINARY" ]]; then
    echo "⚠️  Release binary not found at ${BINARY}" >&2
    echo "Building now with cargo..." >&2
    (cd "$SCRIPT_DIR" && cargo build --release)
fi

if [[ ! -x "$BINARY" ]]; then
    echo "❌ Failed to build or locate ${BINARY}" >&2
    exit 1
fi

# Helper: read a line from the controlling terminal so stdin stays free.
prompt() {
    local var="$1"
    local text="$2"
    local secret="${3:-}"
    if [[ "$secret" == "secret" ]]; then
        read -rsp "$text" "$var" </dev/tty
        echo "" >&2
    else
        read -rp "$text" "$var" </dev/tty
    fi
}

echo "" >&2
echo "🧠 PR Context Builder" >&2
echo "=====================" >&2
echo "" >&2

# --- Choose data source ---
echo "Choose a data source:" >&2
echo "  1) GitHub PR" >&2
echo "  2) Local git commit range" >&2
echo "  3) Local working-tree changes" >&2
echo "  4) Diff from stdin" >&2
SOURCE=""
prompt SOURCE "Selection [1-4]: "
SOURCE="$(printf '%s' "$SOURCE" | xargs)"

ARGS=()
ENV_EXPORTS=()

if [[ "$SOURCE" == "1" ]]; then
    PR_REF=""
    prompt PR_REF "GitHub PR URL or owner/repo/number: "
    PR_REF="$(printf '%s' "$PR_REF" | xargs)"
    if [[ -z "$PR_REF" ]]; then
        echo "❌ PR reference is required" >&2
        exit 1
    fi
    ARGS+=("--github-pr" "$PR_REF")

    if [[ -n "${GITHUB_TOKEN:-}" ]]; then
        echo "✅ Using GITHUB_TOKEN from environment" >&2
    else
        TOKEN=""
        prompt TOKEN "GitHub token (optional, press Enter to skip): "
        if [[ -n "$TOKEN" ]]; then
            ENV_EXPORTS+=("GITHUB_TOKEN=$TOKEN")
        fi
    fi

    REPO=""
    prompt REPO "Local repo path for enrichment (optional): "
    REPO="$(printf '%s' "$REPO" | xargs)"
    if [[ -n "$REPO" ]]; then
        ARGS+=("--repo" "$REPO")
    fi

elif [[ "$SOURCE" == "2" ]]; then
    RANGE=""
    prompt RANGE "Commit range (e.g. main..feature): "
    RANGE="$(printf '%s' "$RANGE" | xargs)"
    if [[ -z "$RANGE" ]]; then
        echo "❌ Commit range is required" >&2
        exit 1
    fi
    ARGS+=("$RANGE")

    REPO=""
    prompt REPO "Repo path (optional, defaults to current dir): "
    REPO="$(printf '%s' "$REPO" | xargs)"
    if [[ -n "$REPO" ]]; then
        ARGS+=("--repo" "$REPO")
    fi

elif [[ "$SOURCE" == "3" ]]; then
    REPO=""
    prompt REPO "Repo path (optional, defaults to current dir): "
    REPO="$(printf '%s' "$REPO" | xargs)"
    if [[ -n "$REPO" ]]; then
        ARGS+=("--repo" "$REPO")
    fi

elif [[ "$SOURCE" == "4" ]]; then
    ARGS+=("--stdin")
    echo "Paste the diff below and press Ctrl-D when done." >&2
    echo "(Or pipe a diff into this script.)" >&2
    echo "" >&2

else
    echo "❌ Invalid selection" >&2
    exit 1
fi

# --- Optional metadata ---
echo "" >&2
TITLE=""
prompt TITLE "PR title (optional): "
if [[ -n "$TITLE" ]]; then
    ARGS+=("--title" "$TITLE")
fi

AUTHOR=""
prompt AUTHOR "PR author (optional): "
if [[ -n "$AUTHOR" ]]; then
    ARGS+=("--author" "$AUTHOR")
fi

DESC_FILE=""
prompt DESC_FILE "PR description file path (optional): "
DESC_FILE="$(printf '%s' "$DESC_FILE" | xargs)"
if [[ -n "$DESC_FILE" ]]; then
    if [[ -f "$DESC_FILE" ]]; then
        ARGS+=("--description" "$(cat "$DESC_FILE")")
    else
        echo "⚠️  Description file not found: ${DESC_FILE}" >&2
    fi
fi

# --- LLM mode ---
echo "" >&2
BRIEFING=""
prompt BRIEFING "Generate LLM briefing? [y/N]: "
if [[ "$BRIEFING" =~ ^[Yy]$ ]]; then
    ARGS+=("--briefing")

    echo "Choose LLM backend:" >&2
    echo "  1) OpenAI-compatible (requires API key)" >&2
    echo "  2) Local Ollama" >&2
    LLM=""
    prompt LLM "Selection [1-2]: "
    LLM="$(printf '%s' "$LLM" | xargs)"

    if [[ "$LLM" == "1" ]]; then
        if [[ -n "${OPENAI_API_KEY:-}" ]]; then
            echo "✅ Using OPENAI_API_KEY from environment" >&2
        else
            API_KEY=""
            prompt API_KEY "OpenAI API key: " secret
            if [[ -n "$API_KEY" ]]; then
                ENV_EXPORTS+=("OPENAI_API_KEY=$API_KEY")
            fi
        fi

        MODEL=""
        prompt MODEL "Model [gpt-4o-mini]: "
        if [[ -n "$MODEL" ]]; then
            ARGS+=("--model" "$MODEL")
        fi

    elif [[ "$LLM" == "2" ]]; then
        ARGS+=("--ollama")

        OLLAMA_URL=""
        prompt OLLAMA_URL "Ollama URL [http://localhost:11434]: "
        if [[ -n "$OLLAMA_URL" ]]; then
            ARGS+=("--ollama-url" "$OLLAMA_URL")
        fi

        OLLAMA_MODEL=""
        prompt OLLAMA_MODEL "Ollama model [llama3.1]: "
        if [[ -n "$OLLAMA_MODEL" ]]; then
            ARGS+=("--ollama-model" "$OLLAMA_MODEL")
        fi
    else
        echo "❌ Invalid LLM backend" >&2
        exit 1
    fi
fi

# --- Output options ---
echo "" >&2
PRETTY=""
prompt PRETTY "Pretty-print JSON output? [Y/n]: "
PRETTY_LOWER="$(printf '%s' "$PRETTY" | tr '[:upper:]' '[:lower:]' | xargs)"
if [[ -z "$PRETTY_LOWER" || "$PRETTY_LOWER" == "y" || "$PRETTY_LOWER" == "yes" ]]; then
    ARGS+=("--pretty")
fi

# --- Run ---
echo "" >&2
echo "▶ Running pr-context-builder..." >&2
echo "" >&2

if [[ ${#ENV_EXPORTS[@]} -gt 0 ]]; then
    # Export secrets into the child process environment only; do not log them.
    env "${ENV_EXPORTS[@]}" "$BINARY" "${ARGS[@]}"
else
    "$BINARY" "${ARGS[@]}"
fi

echo "" >&2
echo "✅ Done" >&2
