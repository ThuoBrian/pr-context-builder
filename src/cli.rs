use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "pr-context-builder")]
#[command(
    about = "Build a structured PR review context briefing from a local git repo or GitHub PR."
)]
pub struct Args {
    /// Path to the repository to inspect.
    #[arg(short, long, value_name = "PATH")]
    pub repo: Option<PathBuf>,

    /// Commit range to compare, e.g. `main..feature`. If omitted, inspects working-tree changes.
    #[arg(value_name = "RANGE")]
    pub range: Option<String>,

    /// GitHub PR reference: URL (`https://github.com/owner/repo/pull/123`) or spec (`owner/repo/123`).
    #[arg(long, value_name = "REF")]
    pub github_pr: Option<String>,

    /// GitHub personal access token. Can also be set via GITHUB_TOKEN.
    #[arg(long, env = "GITHUB_TOKEN")]
    pub github_token: Option<String>,

    /// Produce the final LLM-powered PR Context Builder briefing instead of raw gathered context.
    #[arg(long)]
    pub briefing: bool,

    /// Prompt style to use for the LLM briefing. Choices: default, local.
    /// 'local' is optimized for smaller local models like llama3.1/llama3.2.
    #[arg(long, default_value = "default", value_parser = ["default", "local"])]
    pub prompt: String,

    /// OpenAI-compatible API key. Can also be set via OPENAI_API_KEY.
    #[arg(long, env = "OPENAI_API_KEY")]
    pub api_key: Option<String>,

    /// LLM model to use with the OpenAI-compatible backend.
    #[arg(long, default_value = "gpt-4o-mini")]
    pub model: String,

    /// Base URL for the OpenAI-compatible LLM API.
    #[arg(long, env = "OPENAI_BASE_URL")]
    pub base_url: Option<String>,

    /// Use a local Ollama server for LLM inference.
    #[arg(long)]
    pub ollama: bool,

    /// Ollama server URL. Can also be set via OLLAMA_URL.
    #[arg(long, env = "OLLAMA_URL")]
    pub ollama_url: Option<String>,

    /// Model name to use with Ollama.
    #[arg(long, default_value = "llama3.1")]
    pub ollama_model: String,

    /// Path to a JSON file containing PR metadata (title, description, author, linked issues).
    #[arg(long, value_name = "PATH")]
    pub metadata: Option<PathBuf>,

    /// PR title.
    #[arg(long)]
    pub title: Option<String>,

    /// PR description.
    #[arg(long)]
    pub description: Option<String>,

    /// PR author.
    #[arg(long)]
    pub author: Option<String>,

    /// Source branch name.
    #[arg(long)]
    pub source_branch: Option<String>,

    /// Target branch name.
    #[arg(long)]
    pub target_branch: Option<String>,

    /// Maximum number of recent commits to include.
    #[arg(long, default_value = "20")]
    pub max_commits: usize,

    /// Maximum file-tree entries to include.
    #[arg(long, default_value = "200")]
    pub max_tree_depth: usize,

    /// Maximum commit history entries per changed file.
    #[arg(long, default_value = "5")]
    pub max_history_per_file: usize,

    /// Read a unified diff from stdin instead of inspecting the repo.
    #[arg(long)]
    pub stdin: bool,

    /// Output pretty-printed JSON.
    #[arg(long)]
    pub pretty: bool,
}
