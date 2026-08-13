use crate::context::{AnalysisPayload, Briefing};
use crate::llm::{LlmBackend, build_user_prompt, parse_briefing_json};
use anyhow::{Context, Result, anyhow};
use reqwest::header::{self, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct OllamaClient {
    client: reqwest::Client,
    base_url: String,
    model: String,
}

impl OllamaClient {
    pub fn new(base_url: Option<String>, model: String) -> Self {
        let base_url = base_url.unwrap_or_else(|| "http://localhost:11434".to_string());
        Self {
            client: reqwest::Client::new(),
            base_url,
            model,
        }
    }
}

impl LlmBackend for OllamaClient {
    fn generate_briefing(
        &self,
        system_prompt: &str,
        payload: AnalysisPayload,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Briefing>> + Send + '_>> {
        let system_prompt = system_prompt.to_string();
        Box::pin(async move {
            let user_message = build_user_prompt(&payload)?;

            let request = ChatRequest {
                model: self.model.clone(),
                messages: vec![
                    RequestMessage {
                        role: "system".to_string(),
                        content: system_prompt.to_string(),
                    },
                    RequestMessage {
                        role: "user".to_string(),
                        content: user_message,
                    },
                ],
                format: Some("json".to_string()),
                stream: false,
            };

            let url = format!("{}/api/chat", self.base_url);
            let mut headers = HeaderMap::new();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );

            let response = self
                .client
                .post(&url)
                .headers(headers)
                .json(&request)
                .send()
                .await
                .context("Ollama request failed")?;

            if !response.status().is_success() {
                let body = response.text().await.unwrap_or_default();
                return Err(anyhow!("Ollama API error: {}", body));
            }

            let completion: ChatResponse = response
                .json()
                .await
                .context("failed to parse Ollama response")?;

            let content = completion
                .message
                .content
                .ok_or_else(|| anyhow!("Ollama returned no content"))?;

            parse_briefing_json(&content)
        })
    }
}

#[derive(Debug, Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<RequestMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    stream: bool,
}

#[derive(Debug, Serialize)]
struct RequestMessage {
    role: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    message: ResponseMessage,
}

#[derive(Debug, Deserialize)]
struct ResponseMessage {
    #[allow(dead_code)]
    role: String,
    content: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_request_serializes_to_json() {
        let request = ChatRequest {
            model: "llama3.1".to_string(),
            messages: vec![
                RequestMessage {
                    role: "system".to_string(),
                    content: "You are a helpful assistant.".to_string(),
                },
                RequestMessage {
                    role: "user".to_string(),
                    content: "Analyze this PR.".to_string(),
                },
            ],
            format: Some("json".to_string()),
            stream: false,
        };

        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("\"model\":\"llama3.1\""));
        assert!(json.contains("\"format\":\"json\""));
        assert!(json.contains("\"stream\":false"));
    }

    #[test]
    fn chat_response_deserializes() {
        let raw = r#"{"message":{"role":"assistant","content":"{\"pr_summary\":{}}"}}"#;
        let response: ChatResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(response.message.role, "assistant");
        assert_eq!(response.message.content.unwrap(), "{\"pr_summary\":{}}");
    }
}
