use crate::context::{ChangedFile, CommitInfo, GatheredContext, PrMetadata, RepoContext};
use anyhow::{Context, Result, anyhow};
use reqwest::header::{self, HeaderMap, HeaderValue};
use serde::Deserialize;

/// A reference to a GitHub pull request.
#[derive(Debug, Clone)]
pub struct PrRef {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

impl PrRef {
    /// Parse a PR reference from a URL like `https://github.com/owner/repo/pull/123`
    /// or a compact spec like `owner/repo/123`.
    pub fn parse(input: &str) -> Result<Self> {
        let trimmed = input.trim();

        // Detect the common mistake of pasting the "create PR" page URL.
        if trimmed.contains("/pull/new/") {
            return Err(anyhow!(
                "{:?} is a 'create pull request' page, not an existing PR. Open it in a browser, create the PR, then use the resulting URL like https://github.com/owner/repo/pull/123",
                input
            ));
        }

        // URL form.
        if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
            let rest = rest.trim_start_matches("github.com/");
            let parts: Vec<&str> = rest.split('/').collect();
            if parts.len() >= 4 && parts[2].eq_ignore_ascii_case("pull") {
                let owner = parts[0].to_string();
                let repo = parts[1].to_string();
                let number = parts[3].parse::<u64>().with_context(|| {
                    format!(
                        "invalid PR number in URL {:?}; expected a number like 123",
                        input
                    )
                })?;
                return Ok(Self {
                    owner,
                    repo,
                    number,
                });
            }
        }

        // Compact form owner/repo/number.
        let parts: Vec<&str> = trimmed.split('/').collect();
        if parts.len() == 3 {
            let owner = parts[0].to_string();
            let repo = parts[1].to_string();
            let number = parts[2]
                .parse::<u64>()
                .with_context(|| format!("invalid PR number in spec {:?}", input))?;
            return Ok(Self {
                owner,
                repo,
                number,
            });
        }

        Err(anyhow!(
            "unable to parse GitHub PR reference {:?}; expected https://github.com/owner/repo/pull/123 or owner/repo/123",
            input
        ))
    }
}

/// Minimal GitHub PR response fields we care about.
#[derive(Debug, Deserialize)]
pub(crate) struct PrResponse {
    title: String,
    body: Option<String>,
    user: GitHubUser,
    head: GitHubBranchRef,
    base: GitHubBranchRef,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GitHubUser {
    login: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GitHubBranchRef {
    label: String,
    #[serde(rename = "ref")]
    ref_name: String,
}

/// PR file entry from the GitHub API.
#[derive(Debug, Deserialize)]
pub(crate) struct PrFile {
    filename: String,
    status: String,
    additions: usize,
    deletions: usize,
    patch: Option<String>,
}

/// PR commit entry from the GitHub API.
#[derive(Debug, Deserialize)]
pub(crate) struct PrCommit {
    sha: String,
    commit: InnerCommit,
    author: Option<GitHubUser>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct InnerCommit {
    message: String,
    committer: GitCommitAuthor,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GitCommitAuthor {
    name: String,
}

/// Client for the GitHub REST API.
pub struct GitHubClient {
    client: reqwest::Client,
    base_url: String,
    token: Option<String>,
}

impl GitHubClient {
    pub fn new(token: Option<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: "https://api.github.com".to_string(),
            token,
        }
    }

    fn auth_headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        );
        headers.insert(
            header::USER_AGENT,
            HeaderValue::from_static("pr-context-builder"),
        );
        if let Some(token) = &self.token {
            let auth = format!("Bearer {}", token);
            headers.insert(
                header::AUTHORIZATION,
                HeaderValue::from_str(&auth).context("invalid GitHub token for header")?,
            );
        }
        Ok(headers)
    }

    /// Fetch a pull request's metadata.
    pub(crate) async fn fetch_pr(&self, pr: &PrRef) -> Result<PrResponse> {
        let url = format!(
            "{}/repos/{}/{}/pulls/{}",
            self.base_url, pr.owner, pr.repo, pr.number
        );
        let response = self
            .client
            .get(&url)
            .headers(self.auth_headers()?)
            .send()
            .await
            .context("GitHub PR request failed")?;

        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!("GitHub API error: {}", body));
        }

        response
            .json()
            .await
            .context("failed to parse GitHub PR response")
    }

    /// Fetch changed files for a pull request.
    pub(crate) async fn fetch_files(&self, pr: &PrRef) -> Result<Vec<PrFile>> {
        let url = format!(
            "{}/repos/{}/{}/pulls/{}/files",
            self.base_url, pr.owner, pr.repo, pr.number
        );
        let response = self
            .client
            .get(&url)
            .headers(self.auth_headers()?)
            .send()
            .await
            .context("GitHub PR files request failed")?;

        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!("GitHub API error: {}", body));
        }

        response
            .json()
            .await
            .context("failed to parse GitHub PR files response")
    }

    /// Fetch the raw unified diff patch for a pull request.
    pub async fn fetch_diff(&self, pr: &PrRef) -> Result<String> {
        let url = format!(
            "{}/repos/{}/{}/pulls/{}",
            self.base_url, pr.owner, pr.repo, pr.number
        );
        let mut headers = self.auth_headers()?;
        headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("application/vnd.github.diff"),
        );

        let response = self
            .client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .context("GitHub PR diff request failed")?;

        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!("GitHub API error: {}", body));
        }

        response
            .text()
            .await
            .context("failed to read GitHub diff response")
    }

    /// Fetch commits in a pull request.
    pub(crate) async fn fetch_commits(&self, pr: &PrRef) -> Result<Vec<PrCommit>> {
        let url = format!(
            "{}/repos/{}/{}/pulls/{}/commits",
            self.base_url, pr.owner, pr.repo, pr.number
        );
        let response = self
            .client
            .get(&url)
            .headers(self.auth_headers()?)
            .send()
            .await
            .context("GitHub PR commits request failed")?;

        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!("GitHub API error: {}", body));
        }

        response
            .json()
            .await
            .context("failed to parse GitHub PR commits response")
    }
}

/// Extract linked issue references like #123 from a PR body.
pub fn linked_issues_from_body(body: Option<&str>) -> Vec<String> {
    let mut issues = Vec::new();
    if let Some(body) = body {
        let re = regex::Regex::new(r"#(\d+)").expect("valid regex");
        for cap in re.captures_iter(body) {
            issues.push(format!("#{}", &cap[1]));
        }
        issues.sort_by(|a, b| {
            let a_num: u64 = a.trim_start_matches('#').parse().unwrap_or(0);
            let b_num: u64 = b.trim_start_matches('#').parse().unwrap_or(0);
            a_num.cmp(&b_num)
        });
        issues.dedup();
    }
    issues
}

/// Build a `PrMetadata` from a GitHub PR response.
fn pr_metadata(pr: &PrResponse) -> PrMetadata {
    PrMetadata {
        title: Some(pr.title.clone()),
        description: pr.body.clone(),
        author: Some(pr.user.login.clone()),
        source_branch: Some(pr.head.label.clone()),
        target_branch: Some(pr.base.label.clone()),
        linked_issues: linked_issues_from_body(pr.body.as_deref()),
    }
}

/// Build a `CommitInfo` from a GitHub PR commit.
fn commit_info(commit: &PrCommit) -> CommitInfo {
    CommitInfo {
        sha: commit.sha.clone(),
        message: commit
            .commit
            .message
            .lines()
            .next()
            .unwrap_or("")
            .to_string(),
        author: commit
            .author
            .as_ref()
            .map(|u| u.login.clone())
            .unwrap_or_else(|| commit.commit.committer.name.clone()),
        timestamp: 0,
    }
}

/// Gather context for a GitHub PR.
///
/// If `repo_path` is provided, local repository context (file tree, dependency files,
/// README summary, and per-file commit history) is merged in.
pub async fn gather_from_github(
    client: &GitHubClient,
    pr_ref: &PrRef,
    repo_path: Option<&std::path::Path>,
    max_history_per_file: usize,
    max_tree_depth: usize,
) -> Result<GatheredContext> {
    let pr = client.fetch_pr(pr_ref).await?;
    let files = client.fetch_files(pr_ref).await?;
    let diff = client.fetch_diff(pr_ref).await?;
    let commits = client.fetch_commits(pr_ref).await?;

    let changed_files: Vec<ChangedFile> = files
        .into_iter()
        .map(|f| ChangedFile {
            path: f.filename,
            change_kind: f.status,
            additions: f.additions,
            deletions: f.deletions,
            patch: f.patch,
            recent_commits: Vec::new(),
        })
        .collect();

    let metadata = pr_metadata(&pr);

    let repo_ctx = if let Some(path) = repo_path {
        let repo = crate::git::open_repo(Some(path))?;
        let mut ctx = crate::git::repo_context(&repo, max_tree_depth)?;
        ctx.branch = Some(pr.head.ref_name.clone());
        ctx
    } else {
        RepoContext {
            root: format!("https://github.com/{}/{}", pr_ref.owner, pr_ref.repo),
            branch: Some(pr.head.ref_name.clone()),
            file_tree: changed_files.iter().map(|f| f.path.clone()).collect(),
            dependency_files: Vec::new(),
            readme_summary: None,
        }
    };

    let mut gathered = GatheredContext {
        metadata,
        repo: repo_ctx,
        changed_files,
        raw_diff: diff,
        recent_commits: commits.iter().map(commit_info).collect(),
    };

    // Supplement per-file history from local repo when available.
    if let Some(path) = repo_path {
        let repo = crate::git::open_repo(Some(path))?;
        for file in &mut gathered.changed_files {
            file.recent_commits =
                crate::git::file_history(&repo, &file.path, max_history_per_file)?;
        }
    }

    Ok(gathered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_compact_pr_ref() {
        let pr = PrRef::parse("anthropic/pr-context-builder/42").unwrap();
        assert_eq!(pr.owner, "anthropic");
        assert_eq!(pr.repo, "pr-context-builder");
        assert_eq!(pr.number, 42);
    }

    #[test]
    fn parse_pr_url() {
        let pr = PrRef::parse("https://github.com/anthropic/pr-context-builder/pull/42").unwrap();
        assert_eq!(pr.owner, "anthropic");
        assert_eq!(pr.repo, "pr-context-builder");
        assert_eq!(pr.number, 42);
    }

    #[test]
    fn parse_invalid_pr_ref() {
        assert!(PrRef::parse("not-a-valid-ref").is_err());
    }

    #[test]
    fn extract_linked_issues() {
        let body = "This PR fixes #42 and relates to #123.\nAlso see #42.";
        let issues = linked_issues_from_body(Some(body));
        assert_eq!(issues, vec!["#42", "#123"]);
    }
}
