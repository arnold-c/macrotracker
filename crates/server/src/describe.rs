//! Text description is parsed by a cloud model; food matches are resolved
//! locally. Model output is never trusted as a food ID or written to storage.
use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use tracker_db::foods;

use crate::{
    AppState, Food,
    ai,
    food_classifier::{Recommendation, Status as ClassifierStatus},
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
    classifier: Recommendation,
    parsing: Option<ai::RequestTrace>,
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
    let parsed = ai::request_traced("describe", INSTRUCTIONS, text, None, |result: &ModelResult| {
        !result.items.is_empty() && result.items.len() <= 20 && result.items.iter().all(|item| {
            !item.search.trim().is_empty() && item.search.len() <= 120
                && item.amount.is_finite() && item.amount > 0.0 && item.amount <= 10000.0
                && !item.unit.trim().is_empty() && item.unit.len() <= 40
        })
    }).await;
    let mut proposals = match_items(state, parsed.result?, |state, query, candidates| async move {
        crate::food_classifier::recommend(state, &query, &candidates).await
    }).await?;
    for proposal in &mut proposals { proposal.parsing = Some(parsed.trace.clone()); }
    Ok(Json(proposals))
}

/// Each parsed item gets its own database candidate list and independent
/// classifier decision. Only ranking changes; stated amounts are preserved.
async fn match_items<Fut>(
    state: AppState,
    result: ModelResult,
    mut recommend: impl FnMut(AppState, String, Vec<Food>) -> Fut,
) -> Result<Vec<Proposal>, StatusCode>
where
    Fut: std::future::Future<Output = Result<Recommendation, StatusCode>> + Send + 'static,
{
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
                    classifier: Recommendation::skipped(ClassifierStatus::NoCandidates),
                    parsing: None,
                })
            })
            .collect()
    })
    .await?;
    // Keep independent item decisions, but do not add all their latencies.
    // Limit in-flight decisions to avoid flooding a provider with 20 requests.
    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(3));
    let mut decisions = tokio::task::JoinSet::new();
    for (index, proposal) in proposals.iter().enumerate() {
        if proposal.matches.is_empty() { continue; }
        let future = recommend(state.clone(), proposal.search.clone(), proposal.matches.clone());
        let semaphore = semaphore.clone();
        decisions.spawn(async move {
            let _permit = semaphore.acquire_owned().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok::<_, StatusCode>((index, future.await))
        });
    }
    while let Some(decision) = decisions.join_next().await {
        let (index, result) = decision.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
        let proposal = &mut proposals[index];
        let mut recommendation = result.unwrap_or_else(|_| Recommendation::skipped(ClassifierStatus::Failed));
        if let Some(id) = &recommendation.food_id {
            if let Some(index) = proposal.matches.iter().position(|food| food.id == *id) {
                let food = proposal.matches.remove(index);
                proposal.matches.insert(0, food);
            } else {
                recommendation.food_id = None;
                recommendation.status = ClassifierStatus::Failed;
            }
        }
        proposal.classifier = recommendation;
    }
    Ok(proposals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, http::HeaderMap, routing::post};

    #[tokio::test]
    async fn each_parsed_food_is_searched_then_classified_without_logging_or_changing_amounts() {
        use std::sync::{Arc, Mutex};
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", []).unwrap();
        let food = |name: &str| foods::insert_food(&conn, &foods::NewFood {
            source: tracker_core::food::FoodSource::Cnf, source_id: Some(name.into()),
            name: name.into(), brand: None, aliases: None, nutrients: vec![], portions: vec![], barcodes: vec![],
        }).unwrap().unwrap();
        let egg_raw = food("Egg raw");
        let egg_boiled = food("Egg boiled");
        let banana_raw = food("Banana raw");
        let banana_dried = food("Banana dried");
        let state = AppState { database: Arc::new(database), user_id: "user".into() };
        let parsed = || ModelResult { items: vec![
            ModelItem { search: "egg".into(), amount: 2.0, unit: "large".into() },
            ModelItem { search: "banana".into(), amount: 175.0, unit: "g".into() },
            ModelItem { search: "nonexistent".into(), amount: 1.0, unit: "serving".into() },
        ] };
        let seen = Arc::new(Mutex::new(vec![]));
        let calls = seen.clone();
        let chosen_egg = egg_boiled.clone();
        let chosen_banana = banana_dried.clone();
        let proposals = match_items(state.clone(), parsed(), move |_, query, candidates| {
            let chosen = if query == "egg" { chosen_egg.clone() } else { chosen_banana.clone() };
            // The decision model receives only that food's catalogue options.
            assert_eq!(candidates.len(), 2);
            assert!(candidates.iter().all(|food| food.name.to_lowercase().contains(&query)));
            assert!(candidates.iter().any(|food| food.id == chosen));
            calls.lock().unwrap().push(query);
            async move { Ok(Recommendation { food_id: Some(chosen), status: ClassifierStatus::Recommended, trace: None }) }
        }).await.unwrap();
        assert_eq!(*seen.lock().unwrap(), ["egg", "banana"]);
        assert_eq!(proposals[0].matches[0].id, egg_boiled);
        assert_eq!(proposals[1].matches[0].id, banana_dried);
        assert_eq!((proposals[0].amount, proposals[0].unit.as_str()), (2.0, "large"));
        assert_eq!((proposals[1].amount, proposals[1].unit.as_str()), (175.0, "g"));
        assert!(proposals[2].matches.is_empty());
        assert_eq!(proposals[0].classifier.status, ClassifierStatus::Recommended);
        assert_eq!(proposals[2].classifier.status, ClassifierStatus::NoCandidates);
        for decision in [Err(StatusCode::BAD_GATEWAY), Ok(Recommendation::skipped(ClassifierStatus::Abstained)),
            Ok(Recommendation { food_id: Some("invented-id".into()), status: ClassifierStatus::Recommended, trace: None })] {
            let proposals = match_items(state.clone(), parsed(), move |_, _, _| {
                let decision = decision.clone();
                async move { decision }
            }).await.unwrap();
            assert_eq!(proposals[0].matches[0].id, egg_raw);
            assert_eq!(proposals[1].matches[0].id, banana_raw);
        }
        assert_eq!(conn.query_row("SELECT count(*) FROM log_entries", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
    }

    #[tokio::test]
    async fn item_decisions_overlap_but_are_bounded_and_keep_original_order() {
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'); INSERT INTO foods(id,source,name) VALUES ('egg','cnf','Egg');").unwrap();
        let state = AppState { database: Arc::new(database), user_id: "user".into() };
        let current = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let tracked = current.clone();
        let high = peak.clone();
        let mut next = 0;
        let proposals = match_items(state, ModelResult { items: (1..=7).map(|number| ModelItem {
            search: "egg".into(), amount: number as f64, unit: "large".into(),
        }).collect() }, move |_, _, _| {
            let current = tracked.clone();
            let peak = high.clone();
            next += 1;
            let delay = if next % 3 == 1 { 30 } else { 5 };
            async move {
                let active = current.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(active, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                current.fetch_sub(1, Ordering::SeqCst);
                Ok(Recommendation { food_id: Some("egg".into()), status: ClassifierStatus::Recommended, trace: None })
            }
        }).await.unwrap();
        assert_eq!(peak.load(Ordering::SeqCst), 3);
        assert_eq!(current.load(Ordering::SeqCst), 0);
        assert_eq!(proposals.iter().map(|proposal| proposal.amount).collect::<Vec<_>>(), [1., 2., 3., 4., 5., 6., 7.]);
        assert!(proposals.iter().all(|proposal| proposal.classifier.status == ClassifierStatus::Recommended));
    }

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
