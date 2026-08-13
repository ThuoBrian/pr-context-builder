use anyhow::{Context, Result, bail};
use clap::Parser;
use pr_context_builder::cli::Args;
use pr_context_builder::context::{AnalysisPayload, GatheredOutput, PrMetadata};
use pr_context_builder::enrich::enrich;
use pr_context_builder::git::{
    gather_context, gather_working_tree_context, open_repo, repo_context,
};
use pr_context_builder::llm::LlmClient;
use std::io::{self, Read};
use tracing::{info, warn};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let args = Args::parse();

    let metadata = build_metadata(&args).context("failed to build PR metadata")?;

    let gathered = if args.stdin {
        let mut raw_diff = String::new();
        io::stdin()
            .read_to_string(&mut raw_diff)
            .context("failed to read diff from stdin")?;

        if raw_diff.trim().is_empty() {
            bail!("no diff provided on stdin");
        }

        let repo = open_repo(args.repo.as_deref())?;
        let repo_ctx = repo_context(&repo, args.max_tree_depth)?;

        pr_context_builder::context::GatheredContext {
            metadata,
            repo: repo_ctx,
            changed_files: Vec::new(),
            raw_diff,
            recent_commits: Vec::new(),
        }
    } else if let Some(range) = &args.range {
        gather_context(
            args.repo.as_deref(),
            range,
            metadata,
            args.max_commits,
            args.max_tree_depth,
            args.max_history_per_file,
        )
        .context("failed to gather context from commit range")?
    } else {
        gather_working_tree_context(
            args.repo.as_deref(),
            metadata,
            args.max_commits,
            args.max_tree_depth,
            args.max_history_per_file,
        )
        .context("failed to gather working-tree context")?
    };

    let enriched = enrich(&gathered);

    if args.briefing {
        let api_key = args
            .api_key
            .ok_or_else(|| anyhow::anyhow!("--api-key is required in briefing mode"))?;

        let prompt = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/prompts/pr_context_builder.txt"
        ));
        let client = LlmClient::new(api_key, args.base_url, args.model);

        info!("Sending gathered context to LLM for briefing generation...");
        let payload = AnalysisPayload {
            gathered: gathered.clone(),
            enriched: enriched.clone(),
        };

        let briefing = client
            .generate_briefing(prompt, payload)
            .await
            .context("LLM briefing generation failed")?;

        print_json(&briefing, args.pretty)?;
    } else {
        let output = GatheredOutput { gathered, enriched };
        print_json(&output, args.pretty)?;
    }

    Ok(())
}

fn build_metadata(args: &Args) -> Result<PrMetadata> {
    let mut metadata = if let Some(path) = &args.metadata {
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read metadata file {:?}", path))?;
        serde_json::from_str(&content).context("metadata file is not valid JSON")?
    } else {
        PrMetadata::default()
    };

    if let Some(v) = &args.title {
        metadata.title = Some(v.clone());
    }
    if let Some(v) = &args.description {
        metadata.description = Some(v.clone());
    }
    if let Some(v) = &args.author {
        metadata.author = Some(v.clone());
    }
    if let Some(v) = &args.source_branch {
        metadata.source_branch = Some(v.clone());
    }
    if let Some(v) = &args.target_branch {
        metadata.target_branch = Some(v.clone());
    }

    if metadata.title.is_none() && metadata.source_branch.is_none() {
        warn!("No PR title or source branch provided; consider using --title or --metadata");
    }

    Ok(metadata)
}

fn print_json<T: serde::Serialize>(value: &T, pretty: bool) -> Result<()> {
    let json = if pretty {
        serde_json::to_string_pretty(value).context("failed to serialize output")?
    } else {
        serde_json::to_string(value).context("failed to serialize output")?
    };
    println!("{}", json);
    Ok(())
}
