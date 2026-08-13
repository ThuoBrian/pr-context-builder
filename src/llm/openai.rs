use crate::context::{AnalysisPayload, Briefing};
use crate::llm::{LlmBackend, build_user_prompt, parse_briefing_json};
use anyhow::{Context, Result, anyhow};
use reqwest::header::{self, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct OpenAiClient {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
    model: String,
}

impl OpenAiClient {
    pub fn new(api_key: String, base_url: Option<String>, model: String) -> Self {
        let base_url = base_url.unwrap_or_else(|| "https://api.openai.com/v1".to_string());
        Self {
            client: reqwest::Client::new(),
            api_key,
            base_url,
            model,
        }
    }
}

impl LlmBackend for OpenAiClient {
    fn generate_briefing(
        &self,
        system_prompt: &str,
        payload: AnalysisPayload,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Briefing>> + Send + '_>> {
        let system_prompt = system_prompt.to_string();
        Box::pin(async move {
            let user_message = build_user_prompt(&payload)?;

            let request = ChatCompletionRequest {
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
                response_format: Some(ResponseFormat {
                    type_: "json_object".to_string(),
                }),
                temperature: Some(0.2),
            };

            let url = format!("{}/chat/completions", self.base_url);
            let headers = self.auth_headers()?;

            let response = self
                .client
                .post(&url)
                .headers(headers)
                .json(&request)
                .send()
                .await
                .context("OpenAI request failed")?;

            if !response.status().is_success() {
                let body = response.text().await.unwrap_or_default();
                return Err(anyhow!("OpenAI API error: {}", body));
            }

            let completion: ChatCompletionResponse = response
                .json()
                .await
                .context("failed to parse OpenAI response")?;

            let content = completion
                .choices
                .first()
                .and_then(|c| c.message.content.as_ref())
                .ok_or_else(|| anyhow!("OpenAI returned no content"))?;

            parse_briefing_json(content)
        })
    }
}

impl OpenAiClient {
    fn auth_headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        let auth = format!("Bearer {}", self.api_key);
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_str(&auth).context("invalid API key for header")?,
        );
        Ok(headers)
    }
}

#[derive(Debug, Serialize)]
struct ChatCompletionRequest {
    model: String,
    messages: Vec<RequestMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
}

#[derive(Debug, Serialize)]
struct RequestMessage {
    role: String,
    content: String,
}

#[derive(Debug, Serialize)]
struct ResponseFormat {
    #[serde(rename = "type")]
    type_: String,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ResponseMessage,
}

#[derive(Debug, Deserialize)]
struct ResponseMessage {
    #[allow(dead_code)]
    role: String,
    content: Option<String>,
}
