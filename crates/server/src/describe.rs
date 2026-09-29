//! Text description is parsed by a cloud model; food matches are resolved
//! locally. Model output is never trusted as a food ID or written to storage.
use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use tracker_db::foods;

use crate::{
    AppState, Food,
    ai_key::{self, Active, Provider},
    with_db,
};

#[derive(Deserialize)]
pub struct Request {
    text: String,
}

#[derive(Deserialize)]
struct ModelResult {
    items: Vec<ModelItem>,
}

#[derive(Deserialize)]
struct ModelItem {
    search: String,
    amount: f64,
    unit: String,
}

#[derive(Serialize)]
pub struct Proposal {
    search: String,
    amount: f64,
    unit: String,
    matches: Vec<Food>,
}

const INSTRUCTIONS: &str = "Split the described food into separate ingredients eaten. Return JSON with items, each having search (specific food name for catalogue search), amount (positive number), and unit (g, oz, or a household portion such as medium, slice, serving, tbsp). Do not invent foods not mentioned. If amount is unspecified, use 1 serving. Never include explanations.";

fn endpoint(active: &Active) -> String {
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

async fn parse(text: &str, active: &Active, url: &str) -> Result<ModelResult, StatusCode> {
    let client = reqwest::Client::new();
    let request = client.post(url);
    let request = match active.provider {
        Provider::Openai | Provider::Openrouter => request.bearer_auth(&active.secret).json(&serde_json::json!({
            "model": active.model,
            "messages": [{"role": "system", "content": INSTRUCTIONS}, {"role": "user", "content": text}],
            "response_format": {"type": "json_object"}
        })),
        Provider::Anthropic => request.header("x-api-key", &active.secret)
            .header("anthropic-version", "2023-06-01")
            .json(&serde_json::json!({"model": active.model, "max_tokens": 1024,
                "system": INSTRUCTIONS, "messages": [{"role": "user", "content": text}]})),
        Provider::Gemini => request.header("x-goog-api-key", &active.secret).json(&serde_json::json!({
            "systemInstruction": {"parts": [{"text": INSTRUCTIONS}]},
            "contents": [{"role": "user", "parts": [{"text": text}]}],
            "generationConfig": {"responseMimeType": "application/json"}
        })),
    };
    let response = request
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !response.status().is_success() {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let body: serde_json::Value = response.json().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    let content = match active.provider {
        Provider::Openai | Provider::Openrouter => body.pointer("/choices/0/message/content"),
        Provider::Anthropic => body.pointer("/content/0/text"),
        Provider::Gemini => body.pointer("/candidates/0/content/parts/0/text"),
    }
    .and_then(|v| v.as_str())
    .ok_or(StatusCode::BAD_GATEWAY)?;
    serde_json::from_str(content).map_err(|_| StatusCode::BAD_GATEWAY)
}

pub async fn describe(
    State(state): State<AppState>,
    Json(request): Json<Request>,
) -> Result<Json<Vec<Proposal>>, StatusCode> {
    let text = request.text.trim();
    if text.is_empty() || text.len() > 2000 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let active = ai_key::current().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let result = parse(text, &active, &endpoint(&active)).await?;
    ai_key::used(&active.id);
    if result.items.is_empty()
        || result.items.len() > 20
        || result.items.iter().any(|item| {
            item.search.trim().is_empty()
                || item.search.len() > 120
                || !item.amount.is_finite()
                || item.amount <= 0.0
                || item.amount > 10000.0
                || item.unit.trim().is_empty()
                || item.unit.len() > 40
        })
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let user_id = state.user_id.clone();
    let proposals = with_db(state, move |conn| {
        result
            .items
            .into_iter()
            .map(|item| {
                let groups = foods::search_groups(conn, &user_id, &item.search, 5)?;
                let matches = groups
                    .custom
                    .into_iter()
                    .chain(groups.common)
                    .chain(groups.branded)
                    .map(Food::from)
                    .collect();
                Ok(Proposal {
                    search: item.search,
                    amount: item.amount,
                    unit: item.unit,
                    matches,
                })
            })
            .collect()
    })
    .await?;
    Ok(Json(proposals))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, http::HeaderMap, routing::post};

    #[tokio::test]
    async fn parses_completion_from_mock_provider() {
        let app = Router::new().route(
            "/chat",
            post(|headers: HeaderMap| async move {
                assert_eq!(headers.get("authorization").unwrap(), "Bearer test");
                Json(serde_json::json!({"choices": [{"message": {"content":
                "{\"items\":[{\"search\":\"banana\",\"amount\":2,\"unit\":\"medium\"}]}"}}]}))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/chat", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let active = Active {
            id: "1".into(),
            provider: Provider::Openai,
            secret: "test".into(),
            model: "test".into(),
        };
        for provider in [Provider::Openai, Provider::Openrouter] {
            let active = Active {
                provider,
                ..active.clone()
            };
            let result = parse("two bananas", &active, &url).await.unwrap();
            assert_eq!(result.items[0].search, "banana");
            assert_eq!(result.items[0].amount, 2.0);
        }
    }

    #[tokio::test]
    async fn anthropic_and_gemini_use_provider_headers_and_parse_responses() {
        let app = Router::new()
            .route(
                "/anthropic",
                post(|headers: HeaderMap| async move {
                    assert_eq!(headers.get("x-api-key").unwrap(), "test-secret");
                    Json(serde_json::json!({"content": [{"type": "text", "text":
                "{\"items\":[{\"search\":\"egg\",\"amount\":1,\"unit\":\"large\"}]}"}]}))
                }),
            )
            .route(
                "/gemini",
                post(|headers: HeaderMap| async move {
                    assert_eq!(headers.get("x-goog-api-key").unwrap(), "test-secret");
                    Json(
                        serde_json::json!({"candidates": [{"content": {"parts": [{"text":
                "{\"items\":[{\"search\":\"egg\",\"amount\":1,\"unit\":\"large\"}]}"}]}}]}),
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        for (provider, path) in [
            (Provider::Anthropic, "anthropic"),
            (Provider::Gemini, "gemini"),
        ] {
            let active = Active {
                id: "1".into(),
                provider,
                secret: "test-secret".into(),
                model: "test".into(),
            };
            let result = parse("an egg", &active, &format!("{url}/{path}"))
                .await
                .unwrap();
            assert_eq!(result.items[0].search, "egg");
        }
    }
}
