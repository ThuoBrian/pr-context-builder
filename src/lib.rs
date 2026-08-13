pub mod cli;
pub mod context;
pub mod enrich;
pub mod git;
pub mod github;
pub mod llm;

pub use context::{
    AnalysisPayload, Briefing, ChangedFile, CommitInfo, GatheredContext, GatheredOutput,
    PrMetadata, RepoContext,
};
pub use enrich::enrich;
pub use git::{
    gather_context, gather_working_tree_context, open_repo, repo_context, resolve_range,
};
pub use github::{GitHubClient, PrRef, gather_from_github};
pub use llm::{LlmBackend, OllamaClient, OpenAiClient};
