//! Read-only cloud model requests. Responses are proposals, never writes.
use axum::http::StatusCode;
use serde::de::DeserializeOwned;

use crate::ai_key::{Active, Provider};

/// Retry once with the explicit fallback on provider/JSON failures or invalid
/// proposals. Client input errors never trigger another paid request.
pub async fn request<T: DeserializeOwned>(
    task: &str, prompt: &str, text: &str, image: Option<&str>,
    validate: impl Fn(&T) -> bool,
) -> Result<T, StatusCode> {
    request_with(crate::ai_key::attempts(task), prompt, text, image, validate, endpoint).await
}

async fn request_with<T: DeserializeOwned>(
    attempts: Vec<Active>, prompt: &str, text: &str, image: Option<&str>,
    validate: impl Fn(&T) -> bool, endpoint: impl Fn(&Active) -> String,
) -> Result<T, StatusCode> {
    if let Some(image) = image { image_parts(image)?; }
    if attempts.is_empty() { return Err(StatusCode::SERVICE_UNAVAILABLE); }
    for active in attempts {
        crate::ai_key::used(&active.id);
        match complete(prompt, text, image, &active, &endpoint(&active)).await {
            Ok(value) if validate(&value) => return Ok(value),
            Err(StatusCode::BAD_REQUEST) => return Err(StatusCode::BAD_REQUEST),
            _ => {},
        }
    }
    Err(StatusCode::BAD_GATEWAY)
}

pub fn endpoint(active: &Active) -> String {
    if let Ok(url) = std::env::var("TRACKER_AI_URL") {
        return url;
    }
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

pub async fn complete<T: DeserializeOwned>(
    prompt: &str,
    text: &str,
    image: Option<&str>,
    active: &Active,
    url: &str,
) -> Result<T, StatusCode> {
    let client = reqwest::Client::new();
    let request = client.post(url);
    let parts = image.map(image_parts).transpose()?;
    let request = match active.provider {
        Provider::Openai | Provider::Openrouter => {
            let content = if let Some((_, _)) = parts {
                serde_json::json!([{"type": "text", "text": text}, {"type": "image_url", "image_url": {"url": image.unwrap()}}])
            } else {
                serde_json::json!(text)
            };
            request.bearer_auth(&active.secret).json(&serde_json::json!({
                "model": active.model, "messages": [{"role": "system", "content": prompt}, {"role": "user", "content": content}],
                "response_format": {"type": "json_object"}
            }))
        }
        Provider::Anthropic => {
            let content = if let Some((mime, data)) = parts {
                serde_json::json!([{"type":"text","text":text}, {"type":"image","source":{"type":"base64","media_type":mime,"data":data}}])
            } else {
                serde_json::json!(text)
            };
            request
                .header("x-api-key", &active.secret)
                .header("anthropic-version", "2023-06-01")
                .json(
                    &serde_json::json!({"model": active.model, "max_tokens": 4096,
                    "system": prompt, "messages": [{"role":"user","content":content}]}),
                )
        }
        Provider::Gemini => {
            let mut parts_json = vec![serde_json::json!({"text": text})];
            if let Some((mime, data)) = parts {
                parts_json.push(serde_json::json!({"inline_data": {"mime_type":mime,"data":data}}));
            }
            request
                .header("x-goog-api-key", &active.secret)
                .json(&serde_json::json!({
                    "systemInstruction": {"parts": [{"text": prompt}]},
                    "contents": [{"role":"user", "parts": parts_json}],
                    "generationConfig": {"responseMimeType": "application/json"}
                }))
        }
    };
    let response = request
        .timeout(std::time::Duration::from_secs(45))
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !response.status().is_success() {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let body: serde_json::Value = response.json().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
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
    .ok_or(StatusCode::BAD_GATEWAY)?;
    serde_json::from_str(content).map_err(|_| StatusCode::BAD_GATEWAY)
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
                Ok(Json(serde_json::json!({"choices":[{"message":{"content":content}}]})))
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
