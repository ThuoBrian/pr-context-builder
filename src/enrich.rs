use crate::context::{EnrichedContext, GatheredContext};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Analyze gathered context and produce rule-based enrichment signals.
pub fn enrich(ctx: &GatheredContext) -> EnrichedContext {
    let mut enriched = EnrichedContext::default();

    let mut language_set: HashSet<String> = HashSet::new();
    let mut framework_set: HashSet<String> = HashSet::new();

    for file in &ctx.changed_files {
        let path = Path::new(&file.path);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();

        if let Some(lang) = language_from_extension(&ext) {
            language_set.insert(lang);
        }

        if let Some(frameworks) = frameworks_from_path(&file.path) {
            for f in frameworks {
                framework_set.insert(f);
            }
        }

        if is_migration_file(&file.path) {
            enriched.has_migrations = true;
            enriched.migration_files.push(file.path.clone());
        }

        if is_config_file(&file.path) {
            enriched.has_config_changes = true;
            enriched.config_files.push(file.path.clone());
        }

        if is_test_file(&file.path) {
            enriched.test_files.push(file.path.clone());
        }
    }

    for file in &ctx.changed_files {
        if !is_test_file(&file.path) && !has_associated_test(&file.path, &ctx.changed_files) {
            enriched.untested_files.push(file.path.clone());
        }
    }

    enriched.languages = language_set.into_iter().collect();
    enriched.frameworks = framework_set.into_iter().collect();

    enriched.downstream_consumers = find_downstream_consumers(ctx);
    enriched.sensitive_keywords_found = find_sensitive_keywords(ctx);

    enriched
}

fn language_from_extension(ext: &str) -> Option<String> {
    match ext {
        "rs" => Some("Rust".to_string()),
        "py" => Some("Python".to_string()),
        "js" | "jsx" | "mjs" | "cjs" => Some("JavaScript".to_string()),
        "ts" | "tsx" => Some("TypeScript".to_string()),
        "go" => Some("Go".to_string()),
        "java" => Some("Java".to_string()),
        "kt" => Some("Kotlin".to_string()),
        "swift" => Some("Swift".to_string()),
        "rb" => Some("Ruby".to_string()),
        "php" => Some("PHP".to_string()),
        "cs" => Some("C#".to_string()),
        "cpp" | "cc" | "cxx" => Some("C++".to_string()),
        "c" => Some("C".to_string()),
        "h" | "hpp" => Some("C/C++ Header".to_string()),
        "sql" => Some("SQL".to_string()),
        "sh" | "bash" => Some("Shell".to_string()),
        "yml" | "yaml" => Some("YAML".to_string()),
        "json" => Some("JSON".to_string()),
        "toml" => Some("TOML".to_string()),
        "tf" | "hcl" => Some("Terraform/HCL".to_string()),
        _ => None,
    }
}

fn frameworks_from_path(path: &str) -> Option<Vec<String>> {
    let lowered = path.to_lowercase();
    let mut frameworks = Vec::new();

    if lowered.contains("react") || lowered.ends_with(".tsx") || lowered.ends_with(".jsx") {
        frameworks.push("React".to_string());
    }
    if lowered.contains("vue") || lowered.ends_with(".vue") {
        frameworks.push("Vue".to_string());
    }
    if lowered.contains("angular") {
        frameworks.push("Angular".to_string());
    }
    if lowered.contains("django") || lowered.contains("flask") || lowered.contains("fastapi") {
        frameworks.push("Python Web Framework".to_string());
    }
    if lowered.contains("rails") || lowered.contains("activerecord") {
        frameworks.push("Ruby on Rails".to_string());
    }
    if lowered.contains("spring") {
        frameworks.push("Spring".to_string());
    }
    if lowered.contains("laravel") {
        frameworks.push("Laravel".to_string());
    }
    if lowered.contains("next") {
        frameworks.push("Next.js".to_string());
    }
    if lowered.contains("cargo.toml") || lowered.contains(".rs") {
        frameworks.push("Cargo/Rust".to_string());
    }

    if frameworks.is_empty() {
        None
    } else {
        Some(frameworks)
    }
}

fn is_migration_file(path: &str) -> bool {
    let lowered = path.to_lowercase();
    lowered.contains("migration")
        || lowered.contains("/migrations/")
        || lowered.contains("schema")
        || lowered.contains("db/migrate")
        || (lowered.contains("alembic") && lowered.ends_with(".py"))
        || lowered.contains("flyway")
        || lowered.contains("liquibase")
}

fn is_config_file(path: &str) -> bool {
    let lowered = path.to_lowercase();
    lowered.contains("config")
        || lowered.starts_with(".")
        || lowered.ends_with(".yaml")
        || lowered.ends_with(".yml")
        || lowered.ends_with(".json")
        || lowered.ends_with(".toml")
        || lowered.ends_with(".ini")
        || lowered.ends_with(".env")
        || lowered == "dockerfile"
        || lowered.ends_with("compose.yml")
        || lowered.ends_with("compose.yaml")
        || lowered.contains("terraform")
}

fn is_test_file(path: &str) -> bool {
    let lowered = path.to_lowercase();
    lowered.contains("test")
        || lowered.contains("spec")
        || lowered.contains("__tests__")
        || lowered.contains("tests/")
        || lowered.contains("test_")
        || lowered.ends_with("_test.go")
        || lowered.ends_with(".test.js")
        || lowered.ends_with(".test.ts")
        || lowered.ends_with(".spec.js")
        || lowered.ends_with(".spec.ts")
        || lowered.ends_with("_spec.rb")
}

fn has_associated_test(path: &str, changed_files: &[crate::context::ChangedFile]) -> bool {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    changed_files.iter().any(|f| {
        let f_lower = f.path.to_lowercase();
        f_lower.contains(&stem) && is_test_file(&f.path) && f.path != path
    })
}

/// Naive downstream consumer detection: scan the repository file tree for imports
/// matching changed file module names.
fn find_downstream_consumers(ctx: &GatheredContext) -> Vec<String> {
    let repo_root = Path::new(&ctx.repo.root);
    let mut consumers = HashSet::new();

    for changed in &ctx.changed_files {
        let stem = Path::new(&changed.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .replace('_', "-");

        if stem.is_empty() {
            continue;
        }

        for tree_path in &ctx.repo.file_tree {
            let full_path = repo_root.join(tree_path);
            if full_path.is_file()
                && !is_test_file(tree_path)
                && tree_path != &changed.path
                && let Ok(content) = std::fs::read_to_string(&full_path)
                && (content.contains(&stem) || content.contains(&stem.replace('-', "_")))
            {
                consumers.insert(tree_path.clone());
            }
        }
    }

    consumers.into_iter().collect()
}

fn find_sensitive_keywords(ctx: &GatheredContext) -> Vec<String> {
    let patterns: HashMap<&str, &str> = [
        ("password", "password/credential"),
        ("secret", "secret"),
        ("token", "token"),
        ("api_key", "API key"),
        ("apikey", "API key"),
        ("private_key", "private key"),
        ("credit_card", "payment data"),
        ("payment", "payment data"),
        ("ssn", "SSN/PII"),
        ("pii", "PII"),
        ("gdpr", "GDPR"),
        ("hipaa", "HIPAA"),
        ("auth", "auth"),
        ("authorization", "authorization"),
        ("permission", "permission"),
        ("role", "role-based access"),
    ]
    .into_iter()
    .collect();

    let re = Regex::new(r"(?i)\b(password|secret|token|api_key|apikey|private_key|credit_card|payment|ssn|pii|gdpr|hipaa|auth|authorization|permission|role)\b").unwrap();

    let mut found = HashSet::new();
    let combined = format!(
        "{} {} {:?}",
        ctx.raw_diff,
        ctx.changed_files
            .iter()
            .map(|f| &f.path)
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
        ctx.repo.dependency_files
    );

    for cap in re.captures_iter(&combined) {
        let word = cap[0].to_lowercase();
        if let Some(label) = patterns.get(word.as_str()) {
            found.insert(label.to_string());
        }
    }

    found.into_iter().collect()
}
