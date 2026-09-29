//! Text description is parsed by a cloud model; food matches are resolved
//! locally. Model output is never trusted as a food ID or written to storage.
use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use tracker_db::foods;

use crate::{
    AppState, Food,
    ai,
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

#[cfg(test)]
use crate::ai_key::{Active, Provider};

#[cfg(test)]
async fn parse(text: &str, active: &Active, url: &str) -> Result<ModelResult, StatusCode> {
    ai::complete(INSTRUCTIONS, text, None, active, url).await
}

pub async fn describe(
    State(state): State<AppState>,
    Json(request): Json<Request>,
) -> Result<Json<Vec<Proposal>>, StatusCode> {
    let text = request.text.trim();
    if text.is_empty() || text.len() > 2000 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let result: ModelResult = ai::request("describe", INSTRUCTIONS, text, None, |result: &ModelResult| {
        !result.items.is_empty() && result.items.len() <= 20 && result.items.iter().all(|item| {
            !item.search.trim().is_empty() && item.search.len() <= 120
                && item.amount.is_finite() && item.amount > 0.0 && item.amount <= 10000.0
                && !item.unit.trim().is_empty() && item.unit.len() <= 40
        })
    }).await?;
    let user_id = state.user_id.clone();
    let mut proposals: Vec<Proposal> = with_db(state.clone(), move |conn| {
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
    for proposal in &mut proposals {
        if let Ok(Some(id)) = crate::food_classifier::recommend(state.clone(), &proposal.search, &proposal.matches).await {
            if let Some(index) = proposal.matches.iter().position(|food| food.id == id) {
                let food = proposal.matches.remove(index);
                proposal.matches.insert(0, food);
            }
        }
    }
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
