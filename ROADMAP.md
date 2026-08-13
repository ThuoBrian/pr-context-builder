# Roadmap: pr-context-builder

## Product goal
Build the best **local-first, engineer-owned code review context tool** for users who:
- Don't want code reviewed by a cloud service
- Want to own their review workflow
- Need a structured briefing they can reason about
- Want to plug the output into their own tools (Slack, Notion, review comments)

## Current status
- Core CLI works: local git, GitHub API, Ollama, OpenAI
- Tested end-to-end against PR #1 on `ThuoBrian/pr-context-builder`
- Ollama briefing works but local models show schema drift
- Documentation and positioning need improvement

## Priorities (do in order)

### 1. Improve prompt for local models
**Why:** `llama3.2` produced JSON with arrays where strings were expected and invented unrelated findings from the repo tree.

**Next steps:**
- Create `prompts/pr_context_builder_local.txt` with:
  - Stricter schema instructions
  - Few-shot JSON examples
  - Explicit instruction to base findings only on the provided diff/changed files
  - Stronger "no markdown, only JSON" wording
- Add `--prompt` CLI flag to choose between `default` and `local` prompts
- Test `llama3.2` and `llama3.1` again

**Files:** `prompts/pr_context_builder_local.txt`, `src/cli.rs`, `src/main.rs`, `src/llm/mod.rs`

---

### 2. Add `REVIEW.md` support
**Why:** Repo-specific rules make the tool immediately useful for teams (e.g., "auth changes must update tests", "migrations need rollback tests").

**Next steps:**
- Define `REVIEW.md` format (Markdown with rule headings and glob/file conditions)
- Add `src/review_md.rs` to parse and evaluate rules against changed files
- Include rule violations in `review_focus_areas` or as a new `rule_violations` field
- Add example `REVIEW.md` to this repo

**Files:** `src/review_md.rs`, `src/enrich.rs`, example `REVIEW.md`

---

### 3. Add multi-agent review mode
**Why:** Specialized agents (security, tests, API) produce deeper, more reliable findings than a single generic prompt.

**Next steps:**
- Add `src/agents/` with one agent per focus area
- Each agent sends a focused prompt to the same `LlmBackend`
- Add a judge/merger that deduplicates and structures findings into the briefing format
- Add CLI flag `--agents security,tests,api` or `--multi-agent`

**Files:** `src/agents/mod.rs`, `src/agents/security.rs`, `src/agents/tests.rs`, `src/agents/api.rs`, `src/llm/mod.rs`

---

### 4. Add history storage
**Why:** Past PRs touching the same files help reviewers catch regressions and recurring issues.

**Next steps:**
- Use `~/.pr-context-builder/` as the local cache directory
- Save each briefing keyed by repo + PR number or commit range
- Add `--history` flag to include past briefings for the same files in the context payload
- Add command to list/search past briefings

**Files:** `src/history.rs`, `src/main.rs`, `src/context.rs`

---

### 5. Documentation and positioning
**Why:** The README needs to explain *why* this tool exists, not just how to use it.

**Next steps:**
- Rewrite `README.md` with product positioning
- Add `docs/OUTPUT-SCHEMA.md` for integration builders
- Add `docs/INTEGRATIONS.md` with Slack / Markdown / Notion examples
- Add `docs/PRIVACY.md`
- Clean up `.DS_Store` and `briefing-stderr.log`
- Update `.gitignore`

**Files:** `README.md`, `docs/*.md`, `.gitignore`

---

## Quick wins for tomorrow
If you only have 30 minutes, do this:
1. Add `prompts/pr_context_builder_local.txt`
2. Add `--prompt local` CLI flag
3. Run the PR #1 test again with `llama3.2`
4. Commit as "Improve local LLM prompt and add prompt selector"

## Notes
- Keep commits attributed to Brian Thuo via the existing git config.
- Don't chase Qodo feature-for-feature; stay focused on local, transparent, engineer-controlled review context.
