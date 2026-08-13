use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Metadata about the PR, either provided by the user or inferred from git.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PrMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub source_branch: Option<String>,
    pub target_branch: Option<String>,
    pub linked_issues: Vec<String>,
}

/// A single changed file with diff and history information.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub change_kind: String, // added, modified, deleted, renamed
    pub additions: usize,
    pub deletions: usize,
    pub patch: Option<String>,
    pub recent_commits: Vec<CommitInfo>,
}

/// A lightweight commit summary.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommitInfo {
    pub sha: String,
    pub message: String,
    pub author: String,
    pub timestamp: i64,
}

/// Repository-level context extracted from the local working tree.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RepoContext {
    pub root: String,
    pub branch: Option<String>,
    pub file_tree: Vec<String>,
    pub dependency_files: Vec<String>,
    pub readme_summary: Option<String>,
}

/// The full set of inputs gathered from the local repository.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GatheredContext {
    pub metadata: PrMetadata,
    pub repo: RepoContext,
    pub changed_files: Vec<ChangedFile>,
    pub raw_diff: String,
    pub recent_commits: Vec<CommitInfo>,
}

/// Enriched signals produced by rule-based analysis.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EnrichedContext {
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub has_migrations: bool,
    pub migration_files: Vec<String>,
    pub has_config_changes: bool,
    pub config_files: Vec<String>,
    pub untested_files: Vec<String>,
    pub test_files: Vec<String>,
    pub downstream_consumers: Vec<String>,
    pub sensitive_keywords_found: Vec<String>,
}

/// Final output wrapper emitted in gather-only mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatheredOutput {
    pub gathered: GatheredContext,
    pub enriched: EnrichedContext,
}

/// Final PR Context Builder briefing output.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Briefing {
    pub pr_summary: HashMap<String, serde_json::Value>,
    pub technical_context: HashMap<String, serde_json::Value>,
    pub cross_file_impacts: HashMap<String, serde_json::Value>,
    pub historical_patterns: HashMap<String, serde_json::Value>,
    pub security_and_compliance: HashMap<String, serde_json::Value>,
    pub review_focus_areas: HashMap<String, serde_json::Value>,
    pub context_quality: HashMap<String, serde_json::Value>,
}

/// Combined payload sent to the LLM for briefing generation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisPayload {
    pub gathered: GatheredContext,
    pub enriched: EnrichedContext,
}
