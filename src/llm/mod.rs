use crate::context::{AnalysisPayload, Briefing};
use anyhow::{Context, Result};
use std::future::Future;
use std::pin::Pin;

pub mod ollama;
pub mod openai;

pub use ollama::OllamaClient;
pub use openai::OpenAiClient;

/// Trait for LLM backends that can generate a PR Context Builder briefing.
pub trait LlmBackend: Send + Sync {
    fn generate_briefing(
        &self,
        system_prompt: &str,
        payload: AnalysisPayload,
    ) -> Pin<Box<dyn Future<Output = Result<Briefing>> + Send + '_>>;
}

/// Helper used by backends: parse a raw JSON string into a `Briefing`.
pub(crate) fn parse_briefing_json(content: &str) -> Result<Briefing> {
    let json: serde_json::Value =
        serde_json::from_str(content).context("LLM response was not valid JSON")?;

    serde_json::from_value(json).context("LLM response did not match the Briefing schema")
}

/// Build the user prompt text sent to all backends.
pub(crate) fn build_user_prompt(payload: &AnalysisPayload) -> Result<String> {
    Ok(format!(
        "Analyze the following PR context and produce the JSON briefing described in the system prompt.\n\n{}\n\nDo not repeat or echo the input context. Return only the requested JSON briefing. Do not include markdown formatting.",
        serde_json::to_string_pretty(payload).context("failed to serialize payload")?
    ))
}
