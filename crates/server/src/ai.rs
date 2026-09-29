//! Read-only cloud model requests. Responses are proposals, never writes.
use axum::http::StatusCode;
use serde::de::DeserializeOwned;

use crate::ai_key::{Active, PlannedAttempt, Provider};

#[derive(Clone, serde::Serialize)]
pub struct RequestTrace {
    pub task: String,
    pub attempts: Vec<AttemptTrace>,
}

/// No secrets, prompts, food descriptions, raw response bodies or URLs.
#[derive(Clone, serde::Serialize)]
pub struct AttemptTrace {
    pub provider: Provider,
    pub model: String,
    pub credential_id: Option<String>,
    pub fallback: bool,
    pub outcome: &'static str,
    pub reason: Option<&'static str>,
    pub elapsed_ms: u64,
    pub endpoint_override: bool,
    #[serde(flatten)]
    response: ResponseInfo,
}

#[derive(Clone, Default, serde::Serialize)]
struct ResponseInfo {
    http_status: Option<u16>,
    returned_model: Option<String>,
    request_id: Option<String>,
    debug_call_id: Option<String>,
}

pub struct TracedResult<T> {
    pub result: Result<T, StatusCode>,
    pub trace: RequestTrace,
}

struct Failure {
    code: StatusCode,
    reason: &'static str,
    response: ResponseInfo,
}

impl Failure {
    fn gateway(reason: &'static str, response: ResponseInfo) -> Self {
        Self { code: StatusCode::BAD_GATEWAY, reason, response }
    }
}

/// Retry once with the explicit fallback on provider/JSON failures or invalid
/// proposals. Client input errors never trigger another paid request.
pub async fn request<T: DeserializeOwned>(
    task: &str, prompt: &str, text: &str, image: Option<&str>,
    validate: impl Fn(&T) -> bool,
) -> Result<T, StatusCode> {
    request_traced(task, prompt, text, image, validate).await.result
}

pub async fn request_traced<T: DeserializeOwned>(
    task: &str, prompt: &str, text: &str, image: Option<&str>,
    validate: impl Fn(&T) -> bool,
) -> TracedResult<T> {
    execute(task, crate::ai_key::plan(task), prompt, text, image, validate, endpoint).await
}

async fn execute<T: DeserializeOwned>(
    task: &str, plan: Vec<PlannedAttempt>, prompt: &str, text: &str, image: Option<&str>,
    validate: impl Fn(&T) -> bool, endpoint: impl Fn(&Active) -> String,
) -> TracedResult<T> {
    let mut trace = RequestTrace { task: task.into(), attempts: vec![] };
    if let Some(image) = image {
        if let Err(code) = image_parts(image) {
            return TracedResult { result: Err(code), trace };
        }
    }
    for attempt in plan {
        let mut report = AttemptTrace {
            provider: attempt.selection.provider, model: attempt.selection.model,
            credential_id: attempt.credential.as_ref().map(|active| active.id.clone()),
            fallback: attempt.fallback, outcome: "skipped", reason: Some("missing_credential"),
            elapsed_ms: 0, endpoint_override: false, response: ResponseInfo::default(),
        };
        let Some(active) = attempt.credential else {
            record(task, &report);
            trace.attempts.push(report);
            continue;
        };
        let url = endpoint(&active);
        report.endpoint_override = url != provider_endpoint(&active);
        let started = std::time::Instant::now();
        report.outcome = "started";
        report.reason = None;
        record(task, &report);
        crate::ai_key::used(&active.id);
        let response = complete_response(task, prompt, text, image, &active, &url).await;
        report.elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
        let result = match response {
            Ok((value, response)) => {
                report.response = response;
                if validate(&value) {
                    report.outcome = "succeeded";
                    report.reason = None;
                    Some(Ok(value))
                } else {
                    report.outcome = "failed";
                    report.reason = Some("invalid_proposal");
                    None
                }
            }
            Err(error) => {
                report.outcome = "failed";
                report.reason = Some(error.reason);
                report.response = error.response;
                (error.code == StatusCode::BAD_REQUEST).then_some(Err(error.code))
            }
        };
        record(task, &report);
        trace.attempts.push(report);
        if let Some(result) = result { return TracedResult { result, trace }; }
    }
    let code = if trace.attempts.iter().any(|attempt| attempt.outcome == "failed") {
        StatusCode::BAD_GATEWAY
    } else { StatusCode::SERVICE_UNAVAILABLE };
    TracedResult { result: Err(code), trace }
}

fn record(task: &str, attempt: &AttemptTrace) {
    eprintln!("AI attempt {}", serde_json::json!({"task": task, "attempt": attempt}));
}

#[cfg(test)]
async fn request_with<T: DeserializeOwned>(
    attempts: Vec<Active>, prompt: &str, text: &str, image: Option<&str>,
    validate: impl Fn(&T) -> bool, endpoint: impl Fn(&Active) -> String,
) -> Result<T, StatusCode> {
    let plan = attempts.into_iter().enumerate().map(|(index, active)| PlannedAttempt {
        selection: crate::ai_key::ModelSelection { provider: active.provider, model: active.model.clone() },
        credential: Some(active), fallback: index > 0,
    }).collect();
    execute("test", plan, prompt, text, image, validate, endpoint).await.result
}

pub fn endpoint(active: &Active) -> String {
    std::env::var("TRACKER_AI_URL").unwrap_or_else(|_| provider_endpoint(active))
}

fn provider_endpoint(active: &Active) -> String {
    match active.provider {
        Provider::Openai => "https://api.openai.com/v1/chat/completions".into(),
        Provider::Openrouter => "https://openrouter.ai/api/v1/chat/completions".into(),
        Provider::Anthropic => "https://api.anthropic.com/v1/messages".into(),
        Provider::Gemini => format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            active.model
        ),
    }
}

/// A browser-supplied image is only forwarded to the selected provider, not stored.
/// Bound request size and accept only actual base64-encoded JPEG/PNG/WebP data.
pub fn image_parts(image: &str) -> Result<(&str, &str), StatusCode> {
    use base64::Engine;
    let (mime, data) = image
        .strip_prefix("data:")
        .and_then(|s| s.split_once(";base64,"))
        .ok_or(StatusCode::BAD_REQUEST)?;
    if !["image/jpeg", "image/png", "image/webp"].contains(&mime)
        || data.len() > 8_000_000
        || data.is_empty()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if decoded.is_empty()
        || decoded.len() > 6_000_000
        || !match mime {
            "image/jpeg" => decoded.starts_with(&[0xff, 0xd8, 0xff]),
            "image/png" => decoded.starts_with(b"\x89PNG\r\n\x1a\n"),
            _ => decoded.starts_with(b"RIFF") && decoded.get(8..12) == Some(b"WEBP"),
        }
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok((mime, data))
}

#[cfg(test)]
pub async fn complete<T: DeserializeOwned>(
    prompt: &str, text: &str, image: Option<&str>, active: &Active, url: &str,
) -> Result<T, StatusCode> {
    complete_response("test", prompt, text, image, active, url).await.map(|(value, _)| value).map_err(|error| error.code)
}

async fn complete_response<T: DeserializeOwned>(
    task: &str,
    prompt: &str,
    text: &str,
    image: Option<&str>,
    active: &Active,
    url: &str,
) -> Result<(T, ResponseInfo), Failure> {
    let client = reqwest::Client::new();
    let request = client.post(url);
    let parts = image.map(image_parts).transpose().map_err(|code| Failure {
        code, reason: "invalid_input", response: ResponseInfo::default(),
    })?;
    let body = match active.provider {
        Provider::Openai | Provider::Openrouter => {
            let content = if let Some((_, _)) = parts {
                serde_json::json!([{"type": "text", "text": text}, {"type": "image_url", "image_url": {"url": image.unwrap()}}])
            } else {
                serde_json::json!(text)
            };
            serde_json::json!({
                "model": active.model, "messages": [{"role": "system", "content": prompt}, {"role": "user", "content": content}],
                "response_format": {"type": "json_object"}
            })
        }
        Provider::Anthropic => {
            let content = if let Some((mime, data)) = parts {
                serde_json::json!([{"type":"text","text":text}, {"type":"image","source":{"type":"base64","media_type":mime,"data":data}}])
            } else {
                serde_json::json!(text)
            };
            serde_json::json!({"model": active.model, "max_tokens": 4096,
                "system": prompt, "messages": [{"role":"user","content":content}]})
        }
        Provider::Gemini => {
            let mut parts_json = vec![serde_json::json!({"text": text})];
            if let Some((mime, data)) = parts {
                parts_json.push(serde_json::json!({"inline_data": {"mime_type":mime,"data":data}}));
            }
            serde_json::json!({
                "systemInstruction": {"parts": [{"text": prompt}]},
                "contents": [{"role":"user", "parts": parts_json}],
                "generationConfig": {"responseMimeType": "application/json"}
            })
        }
    };
    let debug = crate::ai_debug::begin(task, active, &body, url != provider_endpoint(active));
    let debug_call_id = debug.as_ref().map(|call| call.id().to_owned());
    let request = match active.provider {
        Provider::Openai | Provider::Openrouter => request.bearer_auth(&active.secret),
        Provider::Anthropic => request.header("x-api-key", &active.secret).header("anthropic-version", "2023-06-01"),
        Provider::Gemini => request.header("x-goog-api-key", &active.secret),
    }.json(&body);
    let response = request.timeout(std::time::Duration::from_secs(45)).send().await
        .map_err(|error| {
            let reason = if error.is_timeout() { "timeout" } else { "network_error" };
            if let Some(debug) = &debug { debug.finish(active, &serde_json::json!({"error": reason}), None); }
            Failure::gateway(reason, ResponseInfo { debug_call_id: debug_call_id.clone(), ..ResponseInfo::default() })
        })?;
    let mut info = ResponseInfo {
        http_status: Some(response.status().as_u16()),
        request_id: response.headers().get("x-request-id").and_then(|value| value.to_str().ok())
            .map(|value| value.replace(&active.secret, "[REDACTED]").chars().take(200).collect()),
        returned_model: None,
        debug_call_id,
    };
    let success = response.status().is_success();
    let raw = response.text().await.map_err(|error| {
        let reason = if error.is_timeout() { "timeout" } else { "invalid_response" };
        if let Some(debug) = &debug { debug.finish(active, &serde_json::json!({"error": reason}), info.http_status); }
        Failure::gateway(reason, info.clone())
    })?;
    let parsed = serde_json::from_str::<serde_json::Value>(&raw);
    if let Some(debug) = &debug {
        let body = parsed.as_ref().cloned().unwrap_or_else(|_| serde_json::json!({"raw_response": raw}));
        debug.finish(active, &body, info.http_status);
    }
    if !success { return Err(Failure::gateway("http_error", info)); }
    let body = parsed.map_err(|_| Failure::gateway("invalid_response", info.clone()))?;
    let metadata = |key: &str| body.get(key).and_then(|value| value.as_str())
        .map(|value| value.replace(&active.secret, "[REDACTED]").chars().take(200).collect::<String>());
    info.returned_model = metadata("model").or_else(|| metadata("modelVersion"));
    info.request_id = metadata("id").or(info.request_id);
    let content = match active.provider {
        Provider::Openai | Provider::Openrouter => body.pointer("/choices/0/message/content"),
        Provider::Anthropic => body
            .get("content")
            .and_then(|c| c.as_array())
            .and_then(|a| {
                a.iter()
                    .find(|part| part.get("type").and_then(|t| t.as_str()) == Some("text"))
            })
            .and_then(|part| part.get("text")),
        Provider::Gemini => body.pointer("/candidates/0/content/parts/0/text"),
    }
    .and_then(|v| v.as_str())
    .ok_or_else(|| Failure::gateway("invalid_response", info.clone()))?;
    let value = serde_json::from_str(content).map_err(|_| Failure::gateway("invalid_json", info.clone()))?;
    Ok((value, info))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn images_use_each_providers_vision_format() {
        use axum::{Json, Router, routing::post};
        let app = Router::new().route("/", post(|Json(body): Json<serde_json::Value>| async move {
            if body.get("messages").is_some() && body.get("system").is_some() {
                assert_eq!(body.pointer("/messages/0/content/1/source/media_type").and_then(|v| v.as_str()), Some("image/png"));
                Json(serde_json::json!({"content": [{"type":"text","text":"{\"ok\":true}"}]}))
            } else if body.get("messages").is_some() {
                assert!(body.pointer("/messages/1/content/1/image_url/url").and_then(|v| v.as_str()).unwrap().starts_with("data:image/png;base64,"));
                Json(serde_json::json!({"choices": [{"message": {"content": "{\"ok\":true}"}}]}))
            } else {
                assert_eq!(body.pointer("/contents/0/parts/1/inline_data/mime_type").and_then(|v| v.as_str()), Some("image/png"));
                Json(serde_json::json!({"candidates": [{"content": {"parts": [{"text": "{\"ok\":true}"}]}}]}))
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        for provider in [
            Provider::Openai,
            Provider::Openrouter,
            Provider::Anthropic,
            Provider::Gemini,
        ] {
            let active = Active {
                id: "test".into(),
                provider,
                secret: "secret".into(),
                model: "test".into(),
            };
            let result: serde_json::Value = complete(
                "instructions",
                "read",
                Some("data:image/png;base64,iVBORw0KGgo="),
                &active,
                &url,
            )
            .await
            .unwrap();
            assert_eq!(result["ok"], true);
        }
    }

    #[tokio::test]
    async fn fallback_handles_provider_json_and_proposal_failures_once() {
        use axum::{Json, Router, routing::post};
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        let app = Router::new().route("/", post(move |Json(body): Json<serde_json::Value>| {
            let seen = seen.clone();
            async move {
                seen.fetch_add(1, Ordering::SeqCst);
                let model = body["model"].as_str().unwrap();
                if model == "http_failure" { return Err(StatusCode::TOO_MANY_REQUESTS); }
                let content = match model {
                    "invalid_json" => "not json",
                    "invalid_proposal" => "{\"ok\":false}",
                    _ => "{\"ok\":true}",
                };
                Ok(Json(serde_json::json!({"id":"gen-mock-123", "model":"provider-reported-model", "choices":[{"message":{"content":content}}]})))
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
        let active = |model: &str| Active { id:"mock".into(), provider:Provider::Openrouter, secret:"test".into(), model:model.into() };
        for model in ["http_failure", "invalid_json", "invalid_proposal"] {
            calls.store(0, Ordering::SeqCst);
            let result: serde_json::Value = request_with(vec![active(model),active("backup")], "prompt", "text", None,
                |value: &serde_json::Value| value["ok"] == true, |_| url.clone()).await.unwrap();
            assert_eq!(result["ok"], true);
            assert_eq!(calls.load(Ordering::SeqCst), 2);
        }
        let planned = |model: &str, fallback: bool| PlannedAttempt {
            selection: crate::ai_key::ModelSelection { provider: Provider::Openrouter, model: model.into() },
            credential: Some(active(model)), fallback,
        };
        let traced: TracedResult<serde_json::Value> = execute("food_classifier", vec![planned("http_failure", false), planned("backup", true)],
            "prompt", "text", None, |_| true, |_| url.clone()).await;
        assert!(traced.result.is_ok());
        assert_eq!(traced.trace.attempts[0].response.http_status, Some(429));
        assert_eq!(traced.trace.attempts[0].reason, Some("http_error"));
        assert!(traced.trace.attempts[1].fallback);
        assert_eq!(traced.trace.attempts[1].outcome, "succeeded");
        assert_eq!(traced.trace.attempts[1].response.request_id.as_deref(), Some("gen-mock-123"));
        assert_eq!(traced.trace.attempts[1].response.returned_model.as_deref(), Some("provider-reported-model"));
        assert!(traced.trace.attempts[1].endpoint_override);
        assert!(!serde_json::to_string(&traced.trace).unwrap().contains("test"));
        let mut missing = planned("primary", false);
        missing.credential = None;
        calls.store(0, Ordering::SeqCst);
        let traced: TracedResult<serde_json::Value> = execute("food_classifier", vec![missing, planned("backup", true)],
            "prompt", "text", None, |_| true, |_| url.clone()).await;
        assert!(traced.result.is_ok());
        assert_eq!(traced.trace.attempts[0].reason, Some("missing_credential"));
        assert_eq!(traced.trace.attempts[0].outcome, "skipped");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let mut missing = planned("primary", false);
        missing.credential = None;
        let traced: TracedResult<serde_json::Value> = execute("food_classifier", vec![missing],
            "prompt", "text", None, |_| true, |_| url.clone()).await;
        assert_eq!(traced.result.unwrap_err(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        calls.store(0, Ordering::SeqCst);
        let result: Result<serde_json::Value, _> = request_with(vec![active("primary"), active("backup")], "prompt", "text", Some("invalid"), |_| true, |_| url.clone()).await;
        assert_eq!(result.unwrap_err(), StatusCode::BAD_REQUEST);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let _: serde_json::Value = request_with(vec![active("primary"), active("backup")], "prompt", "text", None, |_| true, |_| url.clone()).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let result: Result<serde_json::Value, _> = request_with(vec![active("http_failure"), active("invalid_json")], "prompt", "text", None, |_| true, |_| url.clone()).await;
        assert_eq!(result.unwrap_err(), StatusCode::BAD_GATEWAY);
        server.abort();
    }

    #[test]
    fn rejects_invalid_images() {
        assert!(image_parts("data:image/svg+xml;base64,PHN2Zz4=").is_err());
        assert!(image_parts("data:image/png;base64,aGVsbG8=").is_err());
        assert!(image_parts("data:image/png;base64,!").is_err());
        assert!(image_parts("data:image/png;base64,iVBORw0KGgo=").is_ok());
    }
}
