use anyhow::Result;
use pr_context_builder::{PrMetadata, enrich, gather_context, repo_context};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn init_repo() -> Result<(TempDir, git2::Repository)> {
    let tmp = TempDir::new()?;
    let repo = git2::Repository::init(tmp.path())?;

    // Configure a committer so we can create commits.
    let mut config = repo.config()?;
    config.set_str("user.name", "Test User")?;
    config.set_str("user.email", "test@example.com")?;

    Ok((tmp, repo))
}

fn commit_file(
    repo: &git2::Repository,
    path: &str,
    content: &str,
    message: &str,
) -> Result<git2::Oid> {
    let workdir = repo.workdir().unwrap();
    let full_path = workdir.join(path);
    if let Some(parent) = full_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&full_path, content)?;

    let mut index = repo.index()?;
    index.add_path(Path::new(path))?;
    index.write()?;

    let tree_id = index.write_tree()?;
    let tree = repo.find_tree(tree_id)?;

    let sig = repo.signature()?;
    let parent_oid = repo.head().ok().and_then(|h| h.target());
    let parents: Vec<git2::Commit> = parent_oid
        .into_iter()
        .flat_map(|oid| repo.find_commit(oid).ok())
        .collect();
    let parent_refs: Vec<&git2::Commit> = parents.iter().collect();

    let oid = repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parent_refs)?;

    Ok(oid)
}

#[test]
fn test_gather_context_from_range() -> Result<()> {
    let (_tmp, repo) = init_repo()?;

    commit_file(
        &repo,
        "src/main.rs",
        "fn main() { println!(\"hello\"); }",
        "initial",
    )?;
    commit_file(
        &repo,
        "src/lib.rs",
        "pub fn add(a: i32, b: i32) -> i32 { a + b }",
        "add lib",
    )?;

    let ctx = gather_context(
        Some(repo.workdir().unwrap()),
        "HEAD~1..HEAD",
        PrMetadata::default(),
        10,
        50,
        5,
    )?;

    assert_eq!(ctx.changed_files.len(), 1);
    assert_eq!(ctx.changed_files[0].path, "src/lib.rs");
    assert_eq!(ctx.changed_files[0].change_kind, "added");
    assert!(ctx.changed_files[0].additions > 0);
    assert!(ctx.raw_diff.contains("src/lib.rs"));
    assert!(!ctx.recent_commits.is_empty());

    Ok(())
}

#[test]
fn test_repo_context_finds_dependencies() -> Result<()> {
    let (_tmp, repo) = init_repo()?;
    commit_file(
        &repo,
        "Cargo.toml",
        "[package]\nname = \"demo\"\n",
        "add cargo.toml",
    )?;
    commit_file(
        &repo,
        "README.md",
        "# Demo\n\nThis is a demo project.\n",
        "add readme",
    )?;

    let ctx = repo_context(&repo, 10)?;

    assert!(ctx.dependency_files.contains(&"Cargo.toml".to_string()));
    assert!(ctx.readme_summary.as_ref().unwrap().contains("Demo"));

    Ok(())
}

#[test]
fn test_enrich_detects_rust_and_tests() {
    use pr_context_builder::context::{ChangedFile, GatheredContext, RepoContext};

    let ctx = GatheredContext {
        changed_files: vec![
            ChangedFile {
                path: "src/auth.rs".to_string(),
                change_kind: "modified".to_string(),
                additions: 10,
                deletions: 2,
                patch: None,
                recent_commits: vec![],
            },
            ChangedFile {
                path: "tests/auth_test.rs".to_string(),
                change_kind: "added".to_string(),
                additions: 20,
                deletions: 0,
                patch: None,
                recent_commits: vec![],
            },
        ],
        repo: RepoContext {
            root: "/tmp".to_string(),
            branch: None,
            file_tree: vec!["src/auth.rs".to_string(), "tests/auth_test.rs".to_string()],
            dependency_files: vec![],
            readme_summary: None,
        },
        ..Default::default()
    };

    let enriched = enrich(&ctx);

    assert!(enriched.languages.contains(&"Rust".to_string()));
    assert!(
        enriched
            .test_files
            .contains(&"tests/auth_test.rs".to_string())
    );
    assert!(enriched.untested_files.is_empty());
    assert!(
        enriched
            .sensitive_keywords_found
            .contains(&"auth".to_string())
    );
}

#[test]
fn test_enrich_flags_untested_files() {
    use pr_context_builder::context::{ChangedFile, GatheredContext, RepoContext};

    let ctx = GatheredContext {
        changed_files: vec![ChangedFile {
            path: "src/payment.rs".to_string(),
            change_kind: "modified".to_string(),
            additions: 5,
            deletions: 1,
            patch: None,
            recent_commits: vec![],
        }],
        repo: RepoContext {
            root: "/tmp".to_string(),
            branch: None,
            file_tree: vec!["src/payment.rs".to_string()],
            dependency_files: vec![],
            readme_summary: None,
        },
        ..Default::default()
    };

    let enriched = enrich(&ctx);

    assert!(
        enriched
            .untested_files
            .contains(&"src/payment.rs".to_string())
    );
    assert!(
        enriched
            .sensitive_keywords_found
            .contains(&"payment data".to_string())
    );
}
