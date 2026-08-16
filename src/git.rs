use crate::context::{ChangedFile, CommitInfo, GatheredContext, PrMetadata, RepoContext};
use anyhow::{Context, Result, anyhow};
use git2::{DiffOptions, Repository};
use std::path::Path;

/// Open a repository at the given path, or the current directory if None.
pub fn open_repo(path: Option<&Path>) -> Result<Repository> {
    let path = path.unwrap_or_else(|| Path::new("."));
    Repository::open(path).with_context(|| format!("failed to open git repo at {:?}", path))
}

#[allow(dead_code)]
/// Resolve a revision spec (branch name, sha, or range) to a commit.
pub fn resolve_commit<'a>(repo: &'a Repository, spec: &str) -> Result<git2::Commit<'a>> {
    let obj = repo
        .revparse_single(spec)
        .with_context(|| format!("failed to resolve revision {:?}", spec))?;
    obj.peel_to_commit()
        .with_context(|| format!("{:?} is not a commit", spec))
}

/// Resolve a range like `main..feature` into (base, head) commits.
pub fn resolve_range<'a>(
    repo: &'a Repository,
    range: &str,
) -> Result<(git2::Commit<'a>, git2::Commit<'a>)> {
    let revspec = repo
        .revparse(range)
        .with_context(|| format!("failed to parse range {:?}", range))?;

    let from = revspec
        .from()
        .ok_or_else(|| anyhow!("range {:?} has no base", range))?
        .peel_to_commit()
        .map_err(|e| anyhow!("base of {:?} is not a commit: {}", range, e))?;

    let to = revspec
        .to()
        .ok_or_else(|| anyhow!("range {:?} has no head", range))?
        .peel_to_commit()
        .map_err(|e| anyhow!("head of {:?} is not a commit: {}", range, e))?;

    Ok((from, to))
}

/// Detect the current branch name, if any.
pub fn current_branch(repo: &Repository) -> Option<String> {
    repo.head()
        .ok()
        .and_then(|head| head.shorthand().map(|s| s.to_string()))
}

/// Render a `git2::Diff` as unified patch text.
fn print_patch(diff: &git2::Diff) -> Result<String> {
    let mut patch = Vec::new();
    diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
        use git2::DiffLineType;
        match line.origin_value() {
            DiffLineType::Addition => patch.push(b'+'),
            DiffLineType::Deletion => patch.push(b'-'),
            DiffLineType::Context => patch.push(b' '),
            // File and hunk headers already include their own prefix in
            // line.content(); do not prepend an origin marker.
            DiffLineType::FileHeader | DiffLineType::HunkHeader | DiffLineType::Binary => {}
            _ => {}
        }
        patch.extend_from_slice(line.content());
        true
    })
    .context("failed to format diff")?;

    String::from_utf8(patch).context("diff is not valid UTF-8")
}

/// Produce a unified diff between two commits.
pub fn diff_commits(repo: &Repository, base: &git2::Commit, head: &git2::Commit) -> Result<String> {
    let base_tree = base.tree().context("failed to read base tree")?;
    let head_tree = head.tree().context("failed to read head tree")?;

    let mut opts = DiffOptions::new();
    opts.patience(true);

    let diff = repo
        .diff_tree_to_tree(Some(&base_tree), Some(&head_tree), Some(&mut opts))
        .context("failed to diff trees")?;

    print_patch(&diff)
}

struct FileAccumulator {
    path: String,
    kind: String,
    additions: std::cell::Cell<usize>,
    deletions: std::cell::Cell<usize>,
}

/// Map a delta status to our `change_kind` string. `untracked_kind` controls how
/// new-but-unstaged files are labeled: tree-to-tree diffs (committed history) call
/// them "untracked" (they shouldn't normally appear there), while tree-to-workdir
/// diffs call them "added", matching the external contract used by callers.
fn delta_kind(status: git2::Delta, untracked_kind: &str) -> String {
    match status {
        git2::Delta::Added => "added",
        git2::Delta::Deleted => "deleted",
        git2::Delta::Modified => "modified",
        git2::Delta::Renamed => "renamed",
        git2::Delta::Copied => "copied",
        git2::Delta::Ignored => "ignored",
        git2::Delta::Untracked => untracked_kind,
        git2::Delta::Typechange => "typechange",
        _ => "other",
    }
    .to_string()
}

/// Collect changed files with additions/deletions stats from a `git2::Diff`.
fn diff_to_changed_files(diff: &git2::Diff, untracked_kind: &str) -> Result<Vec<ChangedFile>> {
    let files: std::cell::RefCell<Vec<FileAccumulator>> = std::cell::RefCell::new(Vec::new());

    diff.foreach(
        &mut |delta, _progress| {
            let old_file = delta.old_file();
            let new_file = delta.new_file();
            let path = new_file
                .path()
                .or_else(|| old_file.path())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let kind = delta_kind(delta.status(), untracked_kind);

            files.borrow_mut().push(FileAccumulator {
                path,
                kind,
                additions: std::cell::Cell::new(0),
                deletions: std::cell::Cell::new(0),
            });
            true
        },
        None,
        None,
        Some(&mut |_delta, _hunk, line| {
            if let Some(current) = files.borrow().last() {
                match line.origin_value() {
                    git2::DiffLineType::Addition => {
                        current.additions.set(current.additions.get() + 1)
                    }
                    git2::DiffLineType::Deletion => {
                        current.deletions.set(current.deletions.get() + 1)
                    }
                    _ => {}
                }
            }
            true
        }),
    )
    .context("failed to iterate diff")?;

    Ok(files
        .into_inner()
        .into_iter()
        .map(|f| ChangedFile {
            path: f.path,
            change_kind: f.kind,
            additions: f.additions.into_inner(),
            deletions: f.deletions.into_inner(),
            patch: None,
            recent_commits: Vec::new(),
        })
        .collect())
}

/// Collect changed files with stats between two commits.
pub fn changed_files(
    repo: &Repository,
    base: &git2::Commit,
    head: &git2::Commit,
) -> Result<Vec<ChangedFile>> {
    let base_tree = base.tree().context("failed to read base tree")?;
    let head_tree = head.tree().context("failed to read head tree")?;

    let mut opts = DiffOptions::new();
    let diff = repo
        .diff_tree_to_tree(Some(&base_tree), Some(&head_tree), Some(&mut opts))
        .context("failed to diff trees")?;

    diff_to_changed_files(&diff, "untracked")
}

/// Recent commits for the whole range, newest first, capped at `limit`.
pub fn recent_commits(
    repo: &Repository,
    base: &git2::Commit,
    head: &git2::Commit,
    limit: usize,
) -> Result<Vec<CommitInfo>> {
    let mut walk = repo.revwalk().context("failed to create revwalk")?;
    walk.push(head.id())
        .context("failed to push head to revwalk")?;
    walk.hide(base.id())
        .context("failed to hide base from revwalk")?;

    let mut commits = Vec::new();
    for oid in walk {
        let oid = oid.context("revwalk error")?;
        let commit = repo.find_commit(oid).context("failed to read commit")?;
        commits.push(commit_info(&commit));
        if commits.len() >= limit {
            break;
        }
    }

    Ok(commits)
}

/// Most recent commits reachable from `head`, newest first, capped at `limit`.
/// Unlike `recent_commits`, this has no lower bound — it is the equivalent of
/// `git log -n limit` rather than a range diff, so it never hides `head` itself.
pub fn recent_commits_from_head(
    repo: &Repository,
    head: &git2::Commit,
    limit: usize,
) -> Result<Vec<CommitInfo>> {
    let mut walk = repo.revwalk().context("failed to create revwalk")?;
    walk.push(head.id())
        .context("failed to push head to revwalk")?;
    walk.set_sorting(git2::Sort::TIME)
        .context("failed to set revwalk sorting")?;

    let mut commits = Vec::new();
    for oid in walk {
        let oid = oid.context("revwalk error")?;
        let commit = repo.find_commit(oid).context("failed to read commit")?;
        commits.push(commit_info(&commit));
        if commits.len() >= limit {
            break;
        }
    }

    Ok(commits)
}

/// Recent commits touching a specific path, capped at `limit`.
pub fn file_history(repo: &Repository, path: &str, limit: usize) -> Result<Vec<CommitInfo>> {
    let mut walk = repo.revwalk().context("failed to create revwalk")?;
    walk.push_head().context("failed to push HEAD to revwalk")?;

    let mut commits = Vec::new();
    for oid in walk {
        let oid = oid.context("revwalk error")?;
        let commit = repo.find_commit(oid).context("failed to read commit")?;

        let touched = commit
            .tree()
            .ok()
            .and_then(|tree| tree.get_path(Path::new(path)).ok())
            .is_some();

        // A crude approximation: path exists in the commit tree. For renames,
        // this misses old names, but it is good enough for context gathering.
        if touched {
            commits.push(commit_info(&commit));
            if commits.len() >= limit {
                break;
            }
        }
    }

    Ok(commits)
}

fn commit_info(commit: &git2::Commit) -> CommitInfo {
    CommitInfo {
        sha: commit.id().to_string(),
        message: commit
            .message()
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("")
            .to_string(),
        author: commit
            .author()
            .name()
            .map(|s| s.to_string())
            .unwrap_or_default(),
        timestamp: commit.time().seconds(),
    }
}

/// Gather repository context: file tree, dependency files, README summary.
pub fn repo_context(repo: &Repository, max_tree_depth: usize) -> Result<RepoContext> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| anyhow!("bare repositories are not supported"))?;
    let root = workdir.to_string_lossy().to_string();

    let branch = current_branch(repo);

    let mut file_tree = Vec::new();
    let mut dependency_files = Vec::new();
    let mut readme_summary = None;

    let entries = std::fs::read_dir(workdir).context("failed to read repo root")?;
    for entry in entries {
        let entry = entry.context("failed to read directory entry")?;
        let path = entry.path();
        let rel = path.strip_prefix(workdir).unwrap_or(&path);
        let rel_str = rel.to_string_lossy().to_string();

        if path.is_file() {
            if is_dependency_file(&rel_str) {
                dependency_files.push(rel_str.clone());
            }
            if rel_str.to_lowercase().starts_with("readme") {
                readme_summary = summarize_file(&path, 20);
            }
            if file_tree.len() < max_tree_depth {
                file_tree.push(rel_str);
            }
        } else if path.is_dir() {
            // Skip hidden dirs and common non-source dirs.
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if !name_str.starts_with('.') && name_str != "target" && name_str != "node_modules" {
                collect_tree(
                    &path,
                    workdir,
                    max_tree_depth,
                    &mut file_tree,
                    &mut dependency_files,
                )?;
            }
        }
    }

    Ok(RepoContext {
        root,
        branch,
        file_tree,
        dependency_files,
        readme_summary,
    })
}

fn collect_tree(
    dir: &Path,
    workdir: &Path,
    max_tree_depth: usize,
    file_tree: &mut Vec<String>,
    dependency_files: &mut Vec<String>,
) -> Result<()> {
    if file_tree.len() >= max_tree_depth {
        return Ok(());
    }

    for entry in std::fs::read_dir(dir).context("failed to read directory")? {
        let entry = entry.context("failed to read directory entry")?;
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if !name_str.starts_with('.') && name_str != "target" && name_str != "node_modules" {
                collect_tree(&path, workdir, max_tree_depth, file_tree, dependency_files)?;
            }
        } else {
            let rel = path.strip_prefix(workdir).unwrap_or(&path);
            let rel_str = rel.to_string_lossy().to_string();
            if is_dependency_file(&rel_str) {
                dependency_files.push(rel_str.clone());
            }
            if file_tree.len() < max_tree_depth {
                file_tree.push(rel_str);
            }
        }
    }

    Ok(())
}

fn is_dependency_file(path: &str) -> bool {
    let lowered = path.to_lowercase();
    lowered.ends_with("cargo.toml")
        || lowered.ends_with("package.json")
        || lowered.ends_with("requirements.txt")
        || lowered.ends_with("pyproject.toml")
        || lowered.ends_with("go.mod")
        || lowered.ends_with("gemfile")
        || lowered.ends_with("pom.xml")
        || lowered.ends_with("build.gradle")
        || lowered == "dockerfile"
        || lowered.ends_with("compose.yml")
        || lowered.ends_with("compose.yaml")
}

fn summarize_file(path: &Path, max_lines: usize) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let summary: Vec<&str> = content.lines().take(max_lines).collect();
    if summary.is_empty() {
        None
    } else {
        Some(summary.join("\n"))
    }
}

/// Gather all context for a commit range into one struct.
pub fn gather_context(
    repo_path: Option<&Path>,
    range: &str,
    metadata: PrMetadata,
    max_commits: usize,
    max_tree_depth: usize,
    max_history_per_file: usize,
) -> Result<GatheredContext> {
    let repo = open_repo(repo_path)?;
    let (base, head) = resolve_range(&repo, range)?;

    let mut changed_files = changed_files(&repo, &base, &head)?;
    for file in &mut changed_files {
        file.recent_commits = file_history(&repo, &file.path, max_history_per_file)?;
    }

    let raw_diff = diff_commits(&repo, &base, &head)?;
    let recent_commits = recent_commits(&repo, &base, &head, max_commits)?;
    let repo_ctx = repo_context(&repo, max_tree_depth)?;

    Ok(GatheredContext {
        metadata,
        repo: repo_ctx,
        changed_files,
        raw_diff,
        recent_commits,
    })
}

/// Gather context from working-tree changes relative to HEAD.
///
/// Diffs HEAD's tree against the working directory (through the index, so both
/// staged and unstaged changes are reflected) to produce a real unified patch with
/// accurate per-file additions/deletions, rather than dumping whole file contents.
pub fn gather_working_tree_context(
    repo_path: Option<&Path>,
    metadata: PrMetadata,
    max_commits: usize,
    max_tree_depth: usize,
    max_history_per_file: usize,
) -> Result<GatheredContext> {
    let repo = open_repo(repo_path)?;
    let head = repo.head()?.peel_to_commit()?;
    let head_tree = head.tree()?;

    let mut opts = DiffOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true)
        .patience(true);

    let diff = repo
        .diff_tree_to_workdir_with_index(Some(&head_tree), Some(&mut opts))
        .context("failed to diff working tree against HEAD")?;

    // New/untracked files are reported as "added" to match this function's
    // previous external contract (derived from git2::Status::INDEX_NEW/WT_NEW).
    let mut changed_files = diff_to_changed_files(&diff, "added")?;
    let raw_diff = print_patch(&diff)?;

    for file in &mut changed_files {
        file.recent_commits = file_history(&repo, &file.path, max_history_per_file)?;
    }

    let recent_commits = recent_commits_from_head(&repo, &head, max_commits)?;
    let repo_ctx = repo_context(&repo, max_tree_depth)?;

    Ok(GatheredContext {
        metadata,
        repo: repo_ctx,
        changed_files,
        raw_diff,
        recent_commits,
    })
}
