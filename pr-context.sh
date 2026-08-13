#!/usr/bin/env bash
set -euo pipefail

# pr-context.sh — friendly interactive wrapper for pr-context-builder
#
# Reads all prompts from /dev/tty so that stdin remains available for
# piped diffs when using the "stdin" data source.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BINARY="${SCRIPT_DIR}/target/release/pr-context-builder"

if [[ ! -x "$BINARY" ]]; then
    echo "⚠️  Release binary not found at ${BINARY}"
    echo "Building now with cargo..."
    (cd "$SCRIPT_DIR" && cargo build --release)
fi

if [[ ! -x "$BINARY" ]]; then
    echo "❌ Failed to build or locate ${BINARY}"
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

echo ""
echo "🧠 PR Context Builder"
echo "====================="
echo ""

# --- Choose data source ---
echo "Choose a data source:"
echo "  1) GitHub PR"
echo "  2) Local git commit range"
echo "  3) Local working-tree changes"
echo "  4) Diff from stdin"
SOURCE=""
prompt SOURCE "Selection [1-4]: "

ARGS=()

if [[ "$SOURCE" == "1" ]]; then
    PR_REF=""
    prompt PR_REF "GitHub PR URL or owner/repo/number: "
    if [[ -z "$PR_REF" ]]; then
        echo "❌ PR reference is required"
        exit 1
    fi
    ARGS+=("--github-pr" "$PR_REF")

    if [[ -n "${GITHUB_TOKEN:-}" ]]; then
        echo "✅ Using GITHUB_TOKEN from environment"
        ARGS+=("--github-token" "$GITHUB_TOKEN")
    else
        TOKEN=""
        prompt TOKEN "GitHub token (optional, press Enter to skip): "
        if [[ -n "$TOKEN" ]]; then
            ARGS+=("--github-token" "$TOKEN")
        fi
    fi

    REPO=""
    prompt REPO "Local repo path for enrichment (optional): "
    if [[ -n "$REPO" ]]; then
        ARGS+=("--repo" "$REPO")
    fi

elif [[ "$SOURCE" == "2" ]]; then
    RANGE=""
    prompt RANGE "Commit range (e.g. main..feature): "
    if [[ -z "$RANGE" ]]; then
        echo "❌ Commit range is required"
        exit 1
    fi
    ARGS+=("$RANGE")

    REPO=""
    prompt REPO "Repo path (optional, defaults to current dir): "
    if [[ -n "$REPO" ]]; then
        ARGS+=("--repo" "$REPO")
    fi

elif [[ "$SOURCE" == "3" ]]; then
    REPO=""
    prompt REPO "Repo path (optional, defaults to current dir): "
    if [[ -n "$REPO" ]]; then
        ARGS+=("--repo" "$REPO")
    fi

elif [[ "$SOURCE" == "4" ]]; then
    ARGS+=("--stdin")
    echo "Paste the diff below and press Ctrl-D when done."
    echo "(Or pipe a diff into this script.)"
    echo ""

else
    echo "❌ Invalid selection"
    exit 1
fi

# --- Optional metadata ---
echo ""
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
if [[ -n "$DESC_FILE" && -f "$DESC_FILE" ]]; then
    ARGS+=("--description" "$(cat "$DESC_FILE")")
fi

# --- LLM mode ---
echo ""
BRIEFING=""
prompt BRIEFING "Generate LLM briefing? [y/N]: "
if [[ "$BRIEFING" =~ ^[Yy]$ ]]; then
    ARGS+=("--briefing")

    echo "Choose LLM backend:"
    echo "  1) OpenAI-compatible (requires API key)"
    echo "  2) Local Ollama"
    LLM=""
    prompt LLM "Selection [1-2]: "

    if [[ "$LLM" == "1" ]]; then
        if [[ -n "${OPENAI_API_KEY:-}" ]]; then
            echo "✅ Using OPENAI_API_KEY from environment"
            ARGS+=("--api-key" "$OPENAI_API_KEY")
        else
            API_KEY=""
            prompt API_KEY "OpenAI API key: " secret
            if [[ -n "$API_KEY" ]]; then
                ARGS+=("--api-key" "$API_KEY")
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
        echo "❌ Invalid LLM backend"
        exit 1
    fi
fi

# --- Output options ---
echo ""
PRETTY=""
prompt PRETTY "Pretty-print JSON output? [Y/n]: "
if [[ ! "$PRETTY" =~ ^[Nn]$ ]]; then
    ARGS+=("--pretty")
fi

# --- Run ---
echo ""
echo "▶ Running: $BINARY ${ARGS[*]}"
echo ""

"$BINARY" "${ARGS[@]}"

echo ""
echo "✅ Done"
