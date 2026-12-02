use crate::stream::fsm::{DualStreamParser, StreamIpcEvent};
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::{watch, Notify};

const DEFAULT_BASE_URL: &str = "http://127.0.0.1:1234/v1";
const FIRST_TOKEN_IDLE_TIMEOUT: Duration = Duration::from_secs(120);
const INTER_CHUNK_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StreamCompletionResult {
    pub thought: String,
    pub dialogue: String,
    pub raw_thought: String,
    pub raw_dialogue: String,
    pub extracted_mood: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SamplingParams {
    pub temperature: f32,
    pub max_tokens: u32,
    pub top_p: Option<f32>,
    pub top_k: Option<i32>,
    pub min_p: Option<f32>,
    pub repetition_penalty: Option<f32>,
    pub presence_penalty: Option<f32>,
    pub frequency_penalty: Option<f32>,
    pub stop_sequences: Vec<String>,
}

impl Default for SamplingParams {
    fn default() -> Self {
        Self {
            temperature: 0.8,
            max_tokens: 1024,
            top_p: Some(0.95),
            top_k: None,
            min_p: Some(0.07),
            repetition_penalty: Some(1.05),
            presence_penalty: None,
            frequency_penalty: None,
            stop_sequences: Vec::new(),
        }
    }
}

pub fn normalize_base_url(url: &str) -> String {
    let mut trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return DEFAULT_BASE_URL.to_string();
    }

    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        trimmed = format!("http://{}", trimmed);
    }

    for suffix in ["/chat/completions", "/completions", "/models", "/api/chat"] {
        if let Some(stripped) = trimmed.strip_suffix(suffix) {
            trimmed = stripped.trim_end_matches('/').to_string();
            break;
        }
    }

    if !trimmed.ends_with("/v1") {
        if let Ok(parsed) = reqwest::Url::parse(&trimmed) {
            let path = parsed.path().trim_matches('/');
            if path.is_empty() {
                trimmed.push_str("/v1");
            }
        } else if !trimmed.contains('/') || trimmed.matches('/').count() <= 2 {
            trimmed.push_str("/v1");
        }
    }
    trimmed
}

fn is_local_endpoint(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("127.0.0.1")
        || lower.contains("localhost")
        || lower.contains("0.0.0.0")
        || lower.contains("://192.168.")
        || lower.contains("://10.")
        || lower.contains("://172.")
}

fn format_reqwest_error(endpoint: &str, err: &reqwest::Error) -> String {
    if err.is_connect() {
        format!(
            "Cannot reach LLM server at {} ({}). Ensure LM Studio, Ollama, koboldcpp, or llama.cpp is running and listening on that port.",
            endpoint, err
        )
    } else if err.is_timeout() {
        format!(
            "Request to {} timed out ({}). The model may still be loading or context size may be too large.",
            endpoint, err
        )
    } else {
        format!("Inference connection error to {}: {}", endpoint, err)
    }
}

fn format_http_error(endpoint: &str, status: reqwest::StatusCode, body: &str, model: &str) -> String {
    let snippet: String = body.trim().chars().take(400).collect();
    match status.as_u16() {
        401 | 403 => format!(
            "Authentication rejected ({}) by {}. Verify your API token. Details: {}",
            status, endpoint, snippet
        ),
        404 => format!(
            "Endpoint or model '{}' not found ({}) at {}. Check base URL and loaded model ID. Details: {}",
            model, status, endpoint, snippet
        ),
        400 | 422 => format!(
            "LLM runner rejected request ({}) for model '{}' at {}: {}",
            status, model, endpoint, snippet
        ),
        _ => format!("LLM runner returned status {} from {}: {}", status, endpoint, snippet),
    }
}

pub struct InferenceClient {
    stream_client: Client,
    probe_client: Client,
    pub base_url: RwLock<String>,
    pub model_name: RwLock<String>,
    pub api_token: RwLock<Option<String>>,
    pub known_models: RwLock<Vec<String>>,
    pub is_abort_requested: AtomicBool,
    pub abort_notify: Arc<Notify>,
    abort_tx: watch::Sender<u64>,
    abort_seq: AtomicU64,
}

impl InferenceClient {
    pub fn new(base_url: &str, model_name: &str) -> Self {
        let (abort_tx, _) = watch::channel(0u64);
        Self {
            stream_client: Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
            probe_client: Client::builder()
                .connect_timeout(Duration::from_secs(2))
                .timeout(Duration::from_secs(4))
                .build()
                .unwrap_or_default(),
            base_url: RwLock::new(normalize_base_url(base_url)),
            model_name: RwLock::new(model_name.trim().to_string()),
            api_token: RwLock::new(None),
            known_models: RwLock::new(Vec::new()),
            is_abort_requested: AtomicBool::new(false),
            abort_notify: Arc::new(Notify::new()),
            abort_tx,
            abort_seq: AtomicU64::new(0),
        }
    }

    pub fn abort(&self) {
        self.is_abort_requested.store(true, Ordering::SeqCst);
        let next = self.abort_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.abort_tx.send(next);
        self.abort_notify.notify_waiters();
    }

    /// Auto-detect running local runner (LM Studio 1234, Ollama 11434, koboldcpp 5001, llama.cpp 8080)
    pub async fn auto_detect() -> Self {
        let probe = Client::builder()
            .connect_timeout(Duration::from_millis(800))
            .timeout(Duration::from_millis(1500))
            .build()
            .unwrap_or_default();

        let candidates = [
            ("http://127.0.0.1:1234/v1", "default"),
            ("http://127.0.0.1:11434/v1", "qwen2.5:7b"),
            ("http://127.0.0.1:5001/v1", "koboldcpp"),
            ("http://127.0.0.1:8080/v1", "default"),
        ];

        for (base, fallback_model) in candidates {
            let models_url = format!("{}/models", base);
            if let Ok(resp) = probe.get(&models_url).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<serde_json::Value>().await {
                        let models = Self::extract_model_ids(&val);
                        if let Some(first) = models.first() {
                            let inst = Self::new(base, first);
                            if let Ok(mut km) = inst.known_models.write() {
                                *km = models;
                            }
                            return inst;
                        }
                    }
                    return Self::new(base, fallback_model);
                }
            }
        }

        // Ollama native /api/tags fallback if /v1/models wasn't active
        if let Ok(resp) = probe.get("http://127.0.0.1:11434/api/tags").send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = val["models"].as_array() {
                        let models: Vec<String> = arr
                            .iter()
                            .filter_map(|m| m["name"].as_str().map(|s| s.to_string()))
                            .filter(|id| !id.contains("embedding"))
                            .collect();
                        if let Some(first) = models.first() {
                            let inst = Self::new("http://127.0.0.1:11434/v1", first);
                            if let Ok(mut km) = inst.known_models.write() {
                                *km = models;
                            }
                            return inst;
                        }
                    }
                }
            }
        }

        Self::new(DEFAULT_BASE_URL, "spark-x2.6-4b-abliterated-fit")
    }

    fn extract_model_ids(val: &serde_json::Value) -> Vec<String> {
        if let Some(data) = val["data"].as_array() {
            return data
                .iter()
                .filter_map(|m| m["id"].as_str().map(|s| s.to_string()))
                .filter(|id| !id.contains("embedding"))
                .collect();
        }
        if let Some(models) = val["models"].as_array() {
            return models
                .iter()
                .filter_map(|m| {
                    m["name"]
                        .as_str()
                        .or_else(|| m["id"].as_str())
                        .map(|s| s.to_string())
                })
                .filter(|id| !id.contains("embedding"))
                .collect();
        }
        Vec::new()
    }

    /// Probes the active runner's `/models` endpoint directly without falling back to cached models.
    pub async fn probe_health(&self) -> Result<Vec<String>, String> {
        let (url, token) = {
            let base = self.base_url.read().unwrap_or_else(|e| e.into_inner());
            let tok = self.api_token.read().unwrap_or_else(|e| e.into_inner()).clone();
            (format!("{}/models", *base), tok)
        };

        let mut req = self.probe_client.get(&url);
        if let Some(t) = token.as_ref() {
            if !t.trim().is_empty() {
                req = req.header("Authorization", format!("Bearer {}", t.trim()));
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format_reqwest_error(&url, &e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_text = resp.text().await.unwrap_or_default();
            return Err(format_http_error(&url, status, &err_text, ""));
        }

        let val = resp
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("Invalid /models JSON from {}: {}", url, e))?;
        let models = Self::extract_model_ids(&val);
        if !models.is_empty() {
            if let Ok(mut km) = self.known_models.write() {
                *km = models.clone();
            }
        }
        Ok(models)
    }

    /// Fetch available model IDs from the active runner's `/v1/models` endpoint (falls back to cache if offline)
    pub async fn fetch_available_models(&self) -> Vec<String> {
        if let Ok(models) = self.probe_health().await {
            if !models.is_empty() {
                return models;
            }
        }
        self.known_models
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_endpoint(&self, base_url: &str, model_name: &str, api_token: Option<String>) {
        if let Ok(mut url) = self.base_url.write() {
            *url = normalize_base_url(base_url);
        }
        if let Ok(mut model) = self.model_name.write() {
            let trimmed = model_name.trim();
            if !trimmed.is_empty() {
                *model = trimmed.to_string();
            }
        }
        if let Ok(mut tok) = self.api_token.write() {
            *tok = api_token;
        }
    }

    pub fn get_info(&self) -> (String, String, Option<String>) {
        let url = self.base_url.read().unwrap_or_else(|e| e.into_inner()).clone();
        let model = self
            .model_name
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let token = self.api_token.read().unwrap_or_else(|e| e.into_inner()).clone();
        (url, model, token)
    }

    pub fn build_request_body(
        endpoint: &str,
        model_name: &str,
        messages: &[serde_json::Value],
        params: &SamplingParams,
    ) -> serde_json::Value {
        let mut stop_tokens = vec![
            "<|im_end|>".to_string(),
            "<end_of_turn|>".to_string(),
            "<|eot_id|>".to_string(),
            "<|turn>user".to_string(),
        ];

        for tok in &params.stop_sequences {
            let t = tok.trim();
            if !t.is_empty() && !t.starts_with('\n') && !stop_tokens.contains(&t.to_string()) && stop_tokens.len() < 8 {
                stop_tokens.push(t.to_string());
            }
        }

        let temp = params.temperature.clamp(0.0, 2.0);
        let max_tok = params.max_tokens.clamp(1, 32768);
        let rp = params.repetition_penalty.unwrap_or(1.05).clamp(0.8, 2.0);
        let min_p = params.min_p.unwrap_or(0.07).clamp(0.0, 1.0);
        let freq_pen = params
            .frequency_penalty
            .unwrap_or_else(|| ((rp - 1.0) * 0.25).clamp(0.0, 0.35));

        let mut body = json!({
            "model": model_name,
            "messages": messages,
            "temperature": temp,
            "max_tokens": max_tok,
            "max_completion_tokens": max_tok,
            "stream": true,
            "stop": stop_tokens,
            "frequency_penalty": freq_pen,
        });

        if let Some(tp) = params.top_p {
            body["top_p"] = json!(tp.clamp(0.01, 1.0));
        }
        if let Some(pp) = params.presence_penalty {
            body["presence_penalty"] = json!(pp.clamp(-2.0, 2.0));
        }

        if is_local_endpoint(endpoint) {
            body["min_p"] = json!(min_p);
            body["repetition_penalty"] = json!(rp);
            body["repeat_penalty"] = json!(rp);
            body["rep_pen"] = json!(rp);

            let mut options = json!({
                "num_predict": max_tok,
                "temperature": temp,
                "repeat_penalty": rp,
                "min_p": min_p,
            });
            if let Some(tp) = params.top_p {
                options["top_p"] = json!(tp.clamp(0.01, 1.0));
            }
            if let Some(tk) = params.top_k {
                if tk > 0 {
                    body["top_k"] = json!(tk);
                    options["top_k"] = json!(tk);
                }
            }
            body["options"] = options;
        }

        body
    }

    /// Stream a chat completion request to the local LLM runner, returning cleaned `(thought, dialogue)`.
    pub async fn stream_chat_completion<F>(
        &self,
        messages: Vec<serde_json::Value>,
        temperature: f32,
        max_tokens: u32,
        top_p: Option<f32>,
        repetition_penalty: Option<f32>,
        min_p: Option<f32>,
        extra_stop_tokens: Option<Vec<String>>,
        on_event: F,
    ) -> Result<(String, String), String>
    where
        F: FnMut(StreamIpcEvent) + Send + 'static,
    {
        let res = self
            .stream_chat_completion_detailed(
                messages,
                temperature,
                max_tokens,
                top_p,
                repetition_penalty,
                min_p,
                extra_stop_tokens,
                on_event,
            )
            .await?;
        Ok((res.thought, res.dialogue))
    }

    /// Stream a chat completion request returning both cleaned UI text and raw telemetry-bearing outputs.
    pub async fn stream_chat_completion_detailed<F>(
        &self,
        messages: Vec<serde_json::Value>,
        temperature: f32,
        max_tokens: u32,
        top_p: Option<f32>,
        repetition_penalty: Option<f32>,
        min_p: Option<f32>,
        extra_stop_tokens: Option<Vec<String>>,
        on_event: F,
    ) -> Result<StreamCompletionResult, String>
    where
        F: FnMut(StreamIpcEvent) + Send + 'static,
    {
        let params = SamplingParams {
            temperature,
            max_tokens,
            top_p,
            top_k: None,
            min_p,
            repetition_penalty,
            presence_penalty: None,
            frequency_penalty: None,
            stop_sequences: extra_stop_tokens.unwrap_or_default(),
        };
        self.stream_chat_completion_with_params_detailed(messages, params, on_event)
            .await
    }

    /// Stream a chat completion request with full `SamplingParams`
    pub async fn stream_chat_completion_with_params<F>(
        &self,
        messages: Vec<serde_json::Value>,
        params: SamplingParams,
        on_event: F,
    ) -> Result<(String, String), String>
    where
        F: FnMut(StreamIpcEvent) + Send + 'static,
    {
        let res = self
            .stream_chat_completion_with_params_detailed(messages, params, on_event)
            .await?;
        Ok((res.thought, res.dialogue))
    }

    /// Stream a chat completion request with full `SamplingParams`, returning cleaned and raw outputs
    pub async fn stream_chat_completion_with_params_detailed<F>(
        &self,
        messages: Vec<serde_json::Value>,
        params: SamplingParams,
        mut on_event: F,
    ) -> Result<StreamCompletionResult, String>
    where
        F: FnMut(StreamIpcEvent) + Send + 'static,
    {
        let (endpoint, model_name, api_token) = {
            let base = self.base_url.read().unwrap_or_else(|e| e.into_inner());
            let model = self.model_name.read().unwrap_or_else(|e| e.into_inner());
            let tok = self.api_token.read().unwrap_or_else(|e| e.into_inner()).clone();
            (format!("{}/chat/completions", *base), model.clone(), tok)
        };

        let body = Self::build_request_body(&endpoint, &model_name, &messages, &params);

        self.is_abort_requested.store(false, Ordering::SeqCst);
        let mut abort_rx = self.abort_tx.subscribe();
        let _ = abort_rx.borrow_and_update();

        // Send initial request with 1 transient retry for 502/503/504 or momentary connection drop
        let mut response_opt = None;
        for attempt in 0..2 {
            let mut req = self.stream_client.post(&endpoint).json(&body);
            if let Some(t) = api_token.as_ref() {
                if !t.trim().is_empty() {
                    req = req.header("Authorization", format!("Bearer {}", t.trim()));
                }
            }

            let resp = tokio::select! {
                biased;
                _ = abort_rx.changed() => {
                    return Ok(StreamCompletionResult::default());
                }
                res = req.send() => res
            };

            match resp {
                Ok(r) if r.status().is_success() => {
                    response_opt = Some(r);
                    break;
                }
                Ok(r) => {
                    let status = r.status();
                    let is_transient = matches!(status.as_u16(), 502 | 503 | 504);
                    let err_text = r.text().await.unwrap_or_default();
                    if is_transient && attempt == 0 && !self.is_abort_requested.load(Ordering::SeqCst) {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        continue;
                    }
                    let msg = format_http_error(&endpoint, status, &err_text, &model_name);
                    on_event(StreamIpcEvent::StreamError { reason: msg.clone() });
                    return Err(msg);
                }
                Err(e) => {
                    if attempt == 0
                        && (e.is_connect() || e.is_request())
                        && !self.is_abort_requested.load(Ordering::SeqCst)
                    {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        continue;
                    }
                    let msg = format_reqwest_error(&endpoint, &e);
                    on_event(StreamIpcEvent::StreamError { reason: msg.clone() });
                    return Err(msg);
                }
            }
        }

        let response = response_opt.ok_or_else(|| "Failed to establish inference response".to_string())?;
        let mut parser = DualStreamParser::new(4096);

        // Fallback if server returned non-streaming application/json instead of text/event-stream
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();

        if content_type.contains("application/json") && !content_type.contains("text/event-stream") {
            let val = response
                .json::<serde_json::Value>()
                .await
                .map_err(|e| format!("Failed to parse JSON response from {}: {}", endpoint, e))?;
            if let Some(err_obj) = val.get("error") {
                let msg = err_obj["message"]
                    .as_str()
                    .unwrap_or("Unknown inference error")
                    .to_string();
                let full_err = format!("LLM runner error from {}: {}", endpoint, msg);
                on_event(StreamIpcEvent::StreamError {
                    reason: full_err.clone(),
                });
                return Err(full_err);
            }

            let choice = &val["choices"][0];
            if let Some(reasoning) = choice["message"]["reasoning_content"]
                .as_str()
                .or_else(|| choice["message"]["reasoning"].as_str())
            {
                for ev in parser.feed_reasoning(reasoning) {
                    on_event(ev);
                }
                for ev in parser.end_thought_if_active() {
                    on_event(ev);
                }
            }
            if let Some(content) = choice["message"]["content"]
                .as_str()
                .or_else(|| choice["text"].as_str())
            {
                for ev in parser.feed_chunk(content) {
                    on_event(ev);
                }
            }
            for ev in parser.finish() {
                on_event(ev);
            }
            return Ok(StreamCompletionResult {
                thought: parser.thought_accum,
                dialogue: parser.dialogue_accum,
                raw_thought: parser.raw_thought_accum,
                raw_dialogue: parser.raw_dialogue_accum,
                extracted_mood: parser.extracted_mood,
            });
        }

        // SSE streaming path
        let mut stream = response.bytes_stream().eventsource();
        let mut was_reasoning = false;
        let mut received_any_token = false;

        while !self.is_abort_requested.load(Ordering::SeqCst) {
            let idle_limit = if received_any_token {
                INTER_CHUNK_IDLE_TIMEOUT
            } else {
                FIRST_TOKEN_IDLE_TIMEOUT
            };

            let next_event = tokio::select! {
                biased;
                _ = abort_rx.changed() => {
                    break;
                }
                timed = tokio::time::timeout(idle_limit, stream.next()) => {
                    match timed {
                        Ok(opt) => opt,
                        Err(_) => {
                            let msg = format!(
                                "SSE stream stalled after {}s waiting for {} from {}",
                                idle_limit.as_secs(),
                                if received_any_token { "next token" } else { "first token" },
                                endpoint
                            );
                            on_event(StreamIpcEvent::StreamError { reason: msg.clone() });
                            return Err(msg);
                        }
                    }
                }
            };

            let Some(event_res) = next_event else {
                break;
            };

            match event_res {
                Ok(event) => {
                    let data = event.data.trim();
                    if data.is_empty() {
                        continue;
                    }
                    if data == "[DONE]" {
                        break;
                    }
                    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(err_obj) = parsed.get("error") {
                            let err_msg = err_obj["message"]
                                .as_str()
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| err_obj.to_string());
                            let full_err = format!("LLM stream error: {}", err_msg);
                            on_event(StreamIpcEvent::StreamError {
                                reason: full_err.clone(),
                            });
                            return Err(full_err);
                        }

                        let choice = &parsed["choices"][0];
                        let delta = &choice["delta"];

                        // 1. Check reasoning / reasoning_content (LM Studio / Ollama / DeepSeek thinking models)
                        if let Some(reasoning) = delta["reasoning_content"]
                            .as_str()
                            .or_else(|| delta["reasoning"].as_str())
                        {
                            if !reasoning.is_empty() {
                                received_any_token = true;
                                was_reasoning = true;
                                for ev in parser.feed_reasoning(reasoning) {
                                    on_event(ev);
                                }
                            }
                        }

                        // 2. Check main content (or completion fallback `text`)
                        if let Some(content) = delta["content"]
                            .as_str()
                            .or_else(|| delta["text"].as_str())
                            .or_else(|| choice["text"].as_str())
                        {
                            if !content.is_empty() {
                                received_any_token = true;
                                if was_reasoning {
                                    was_reasoning = false;
                                    for ev in parser.end_thought_if_active() {
                                        on_event(ev);
                                    }
                                }
                                for ev in parser.feed_chunk(content) {
                                    on_event(ev);
                                }
                                if parser.turn_ended {
                                    break;
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    let msg = format!("SSE stream error: {}", e);
                    on_event(StreamIpcEvent::StreamError { reason: msg });
                    break;
                }
            }
        }

        if was_reasoning {
            for ev in parser.end_thought_if_active() {
                on_event(ev);
            }
        }
        for ev in parser.finish() {
            on_event(ev);
        }

        Ok(StreamCompletionResult {
            thought: parser.thought_accum,
            dialogue: parser.dialogue_accum,
            raw_thought: parser.raw_thought_accum,
            raw_dialogue: parser.raw_dialogue_accum,
            extracted_mood: parser.extracted_mood,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_server(response_bytes: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let _ = socket.write_all(response_bytes.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        format!("http://127.0.0.1:{}/v1", addr.port())
    }

    #[test]
    fn test_normalize_base_url_variants() {
        assert_eq!(normalize_base_url(""), "http://127.0.0.1:1234/v1");
        assert_eq!(normalize_base_url("http://127.0.0.1:1234"), "http://127.0.0.1:1234/v1");
        assert_eq!(normalize_base_url("http://127.0.0.1:11434/"), "http://127.0.0.1:11434/v1");
        assert_eq!(normalize_base_url("127.0.0.1:5001"), "http://127.0.0.1:5001/v1");
        assert_eq!(
            normalize_base_url("http://127.0.0.1:8080/v1/chat/completions"),
            "http://127.0.0.1:8080/v1"
        );
        assert_eq!(
            normalize_base_url("https://proxy.example.com/custom/v1/"),
            "https://proxy.example.com/custom/v1"
        );
    }

    #[test]
    fn test_build_request_body_allows_extra_stops_and_local_params() {
        let params = SamplingParams {
            temperature: 3.5, // clamped to 2.0
            max_tokens: 512,
            top_p: Some(0.9),
            top_k: Some(40),
            min_p: Some(0.05),
            repetition_penalty: Some(1.12),
            presence_penalty: None,
            frequency_penalty: None,
            stop_sequences: vec!["### User:".to_string(), "Assistant:".to_string()],
        };
        let body = InferenceClient::build_request_body(
            "http://127.0.0.1:1234/v1/chat/completions",
            "local-model",
            &[json!({"role": "user", "content": "hi"})],
            &params,
        );

        assert_eq!(body["temperature"], json!(2.0));
        let stops = body["stop"].as_array().unwrap();
        assert!(stops.iter().any(|s| s == "### User:"));
        assert!(stops.iter().any(|s| s == "Assistant:"));
        assert!((body["repeat_penalty"].as_f64().unwrap() - 1.12).abs() < 1e-5);
        assert!((body["repetition_penalty"].as_f64().unwrap() - 1.12).abs() < 1e-5);
        assert_eq!(body["top_k"], json!(40));
        assert_eq!(body["options"]["num_predict"], json!(512));
    }

    #[tokio::test]
    async fn test_sse_streaming_with_reasoning_and_dialogue() {
        let sse = concat!(
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: text/event-stream\r\n",
            "Connection: close\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"Plan reply.\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"*She smiles.* \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"\\\"Welcome!\\\"\\nSTATE_PATCH: [mood=\\\"Warm\\\"]\"}}]}\n\n",
            "data: [DONE]\n\n"
        );
        let base_url = spawn_mock_server(sse).await;
        let client = InferenceClient::new(&base_url, "test-model");

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let events_clone = events.clone();

        let (thought, dialogue) = client
            .stream_chat_completion(
                vec![json!({"role": "user", "content": "Hello"})],
                0.7,
                256,
                Some(0.9),
                Some(1.05),
                Some(0.07),
                None,
                move |ev| {
                    events_clone.lock().unwrap().push(ev);
                },
            )
            .await
            .unwrap();

        assert_eq!(thought, "Plan reply.");
        assert_eq!(dialogue, "*She smiles.* \"Welcome!\"");
        let evs = events.lock().unwrap();
        assert!(evs.iter().any(|e| matches!(e, StreamIpcEvent::ThoughtComplete { .. })));
        assert!(evs.iter().any(|e| matches!(e, StreamIpcEvent::DialogueDelta { .. })));
    }

    #[tokio::test]
    async fn test_sse_error_object_propagates_cleanly() {
        let sse = concat!(
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: text/event-stream\r\n",
            "Connection: close\r\n\r\n",
            "data: {\"error\":{\"message\":\"Context length exceeded\"}}\n\n"
        );
        let base_url = spawn_mock_server(sse).await;
        let client = InferenceClient::new(&base_url, "test-model");

        let res = client
            .stream_chat_completion(
                vec![json!({"role": "user", "content": "Hello"})],
                0.7,
                256,
                None,
                None,
                None,
                None,
                |_| {},
            )
            .await;

        assert!(res.is_err());
        assert!(res.unwrap_err().contains("Context length exceeded"));
    }

    #[tokio::test]
    async fn test_non_streaming_json_fallback() {
        let json_body = r#"{"choices":[{"message":{"reasoning":"Inner thought","content":"\"Direct JSON reply.\""}}]}"#;
        let http_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            json_body.len(),
            json_body
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let _ = socket.write_all(http_resp.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        let base_url = format!("http://127.0.0.1:{}/v1", addr.port());
        let client = InferenceClient::new(&base_url, "test-model");

        let (thought, dialogue) = client
            .stream_chat_completion(
                vec![json!({"role": "user", "content": "Hello"})],
                0.7,
                256,
                None,
                None,
                None,
                None,
                |_| {},
            )
            .await
            .unwrap();

        assert_eq!(thought, "Inner thought");
        assert_eq!(dialogue, "\"Direct JSON reply.\"");
    }

    #[tokio::test]
    async fn test_probe_health_online_and_offline() {
        let models_json = r#"{"data":[{"id":"gemma-4"},{"id":"text-embedding-nomic"}]}"#;
        let http_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            models_json.len(),
            models_json
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = socket.read(&mut buf).await;
                let _ = socket.write_all(http_resp.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });

        let client = InferenceClient::new(&format!("http://127.0.0.1:{}/v1", addr.port()), "gemma-4");
        let models = client.probe_health().await.unwrap();
        assert_eq!(models, vec!["gemma-4".to_string()]);

        // Now server closed -> probe_health returns Err while fetch_available_models returns cached
        assert!(client.probe_health().await.is_err());
        assert_eq!(client.fetch_available_models().await, vec!["gemma-4".to_string()]);
    }

    #[tokio::test]
    async fn test_abort_cancels_active_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"First \"}}]}\n\n";
                let _ = socket.write_all(header.as_bytes()).await;
                // Keep socket open without sending more chunks so abort must wake select!
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });

        let client = Arc::new(InferenceClient::new(
            &format!("http://127.0.0.1:{}/v1", addr.port()),
            "test-model",
        ));
        let client_abort = client.clone();

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            client_abort.abort();
        });

        let (_thought, dialogue) = client
            .stream_chat_completion(
                vec![json!({"role": "user", "content": "Hello"})],
                0.7,
                256,
                None,
                None,
                None,
                None,
                |_| {},
            )
            .await
            .unwrap();

        assert!(client.is_abort_requested.load(Ordering::SeqCst));
        assert_eq!(dialogue, "First");
    }

    #[tokio::test]
    async fn test_stream_chat_completion_detailed_preserves_raw_telemetry() {
        let sse = concat!(
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: text/event-stream\r\n",
            "Connection: close\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>She unties her cloak.\\n@ATTIRE: char.cloak=removed\\n[MEMORY_OP: MILESTONE: Took off cloak]\\nSTATE_PATCH: [mood=\\\"Relaxed\\\"]</thought>\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"*She smiles warmly.* \\\"Much better.\\\"\\nSTATE_PATCH: [scene=\\\"Hearth\\\"]\"}}]}\n\n",
            "data: [DONE]\n\n"
        );
        let base_url = spawn_mock_server(sse).await;
        let client = InferenceClient::new(&base_url, "test-model");

        let res = client
            .stream_chat_completion_detailed(
                vec![json!({"role": "user", "content": "Hello"})],
                0.7,
                256,
                None,
                None,
                None,
                None,
                |_| {},
            )
            .await
            .unwrap();

        assert!(!res.thought.contains("@ATTIRE:"));
        assert!(res.raw_thought.contains("@ATTIRE: char.cloak=removed"));
        assert!(res.raw_thought.contains("[MEMORY_OP: MILESTONE: Took off cloak]"));
        assert_eq!(res.dialogue, "*She smiles warmly.* \"Much better.\"");
        assert!(res.raw_dialogue.contains("STATE_PATCH: [scene=\"Hearth\"]"));
        assert_eq!(res.extracted_mood.as_deref(), Some("Relaxed"));
    }
}
