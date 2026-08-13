use crate::context::{AnalysisPayload, Briefing};
use anyhow::{Context, Result, anyhow};
use reqwest::header::{self, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct LlmClient {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
    model: String,
}

impl LlmClient {
    pub fn new(api_key: String, base_url: Option<String>, model: String) -> Self {
        let base_url = base_url.unwrap_or_else(|| "https://api.openai.com/v1".to_string());
        Self {
            client: reqwest::Client::new(),
            api_key,
            base_url,
            model,
        }
    }

    pub async fn generate_briefing(
        &self,
        system_prompt: &str,
        payload: AnalysisPayload,
    ) -> Result<Briefing> {
        let user_message = format!(
            "Analyze the following PR context and produce a JSON briefing exactly matching the requested schema.\n\n{}\n\nDo not include markdown formatting; output only valid JSON.",
            serde_json::to_string_pretty(&payload).context("failed to serialize payload")?
        );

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
            .context("LLM request failed")?;

        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!("LLM API error: {}", body));
        }

        let completion: ChatCompletionResponse = response
            .json()
            .await
            .context("failed to parse LLM response")?;

        let content = completion
            .choices
            .first()
            .and_then(|c| c.message.content.clone())
            .ok_or_else(|| anyhow!("LLM returned no content"))?;

        let json: Value =
            serde_json::from_str(&content).context("LLM response was not valid JSON")?;

        let briefing: Briefing = serde_json::from_value(json)
            .context("LLM response did not match the Briefing schema")?;

        Ok(briefing)
    }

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
