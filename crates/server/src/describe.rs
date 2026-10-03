//! Text description is parsed by a cloud model; food matches are resolved
//! locally. Model output is never trusted as a food ID or written to storage.
use crate::food_api::Food;
use axum::{Json, http::StatusCode};
use serde::{Deserialize, Serialize};
use tracker_db::foods;

use crate::{
    Owner, ai,
    food_classifier::{Recommendation, Status as ClassifierStatus},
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
    #[serde(default)]
    unit: String,
    #[serde(default)]
    source_text: String,
}

#[derive(Serialize)]
pub struct Proposal {
    pub search: String,
    pub amount: f64,
    pub unit: String,
    pub source_text: String,
    pub source_grams: Option<f64>,
    pub matches: Vec<Food>,
    pub classifier: Recommendation,
    pub parsing: Option<ai::RequestTrace>,
}

const INSTRUCTIONS: &str = "Split the described food into separate ingredients eaten. Return only JSON {\"items\":[{\"search\":string,\"amount\":number,\"unit\":string,\"source_text\":string}]}. Every item needs a specific food name, a positive numeric amount, a NON-EMPTY unit, and the EXACT original ingredient text including its amount copied verbatim into source_text. For comma-, semicolon- or newline-separated ingredient lists, copy each whole ingredient entry into source_text and return one item per entry in order. You may correct spelling in search, NEVER in source_text. Preserve explicit units such as g, oz, slice, tbsp and cup, even without a space between number and unit: 150g means 150 g, NOT 1 piece or 1 serving. For counted foods without a stated size use piece; do not guess large or medium. Only when the amount is unspecified use 1 serving. Never use an empty unit. Do not invent foods, weights or sizes. Examples: 150g foccacia, 70g fried mortadella -> {\"items\":[{\"search\":\"focaccia\",\"amount\":150,\"unit\":\"g\",\"source_text\":\"150g foccacia\"},{\"search\":\"fried mortadella\",\"amount\":70,\"unit\":\"g\",\"source_text\":\"70g fried mortadella\"}]}. two eggs and a slice of sourdough bread -> {\"items\":[{\"search\":\"egg\",\"amount\":2,\"unit\":\"piece\",\"source_text\":\"two eggs\"},{\"search\":\"sourdough bread\",\"amount\":1,\"unit\":\"slice\",\"source_text\":\"a slice of sourdough bread\"}]}. No explanations.";

fn validate(result: &ModelResult) -> Result<(), &'static str> {
    if result.items.is_empty() || result.items.len() > 20 {
        return Err("invalid_item_count");
    }
    for item in &result.items {
        if item.search.trim().is_empty() {
            return Err("empty_search");
        }
        if item.search.len() > 120 {
            return Err("search_too_long");
        }
        if !item.amount.is_finite() || item.amount <= 0.0 || item.amount > 10000.0 {
            return Err("invalid_amount");
        }
        if item.unit.trim().is_empty() {
            return Err("empty_unit");
        }
        if item.unit.len() > 40 {
            return Err("unit_too_long");
        }
    }
    Ok(())
}

/// Only explicit leading mass measures are read locally. No food density,
/// household measure, or missing amount is inferred from a food name.
fn stated_grams(source: &str) -> Option<f64> {
    static MASS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)^\s*(\d+(?:\.\d+)?|\.\d+)\s*(kilograms?|kg|grams?|g|ounces?|oz|pounds?|lbs?)\.?\s+\S").unwrap()
    });
    let matched = MASS.captures(source)?;
    let amount: f64 = matched[1].parse().ok()?;
    let scale = match matched[2].to_ascii_lowercase().as_str() {
        "kg" | "kilogram" | "kilograms" => 1000.0,
        "oz" | "ounce" | "ounces" => 28.349523125,
        "lb" | "lbs" | "pound" | "pounds" => 453.59237,
        _ => 1.0,
    };
    Some(amount * scale)
}

fn validate_input(result: &ModelResult, text: &str) -> Result<(), &'static str> {
    validate(result)?;
    for item in &result.items {
        let source = item.source_text.trim();
        if source.is_empty() {
            return Err("missing_source_text");
        }
        if !text.contains(source) {
            return Err("source_text_not_in_input");
        }
        if let Some(grams) = stated_grams(source) {
            if !grams.is_finite() || grams <= 0.0 || grams > 10000.0 {
                return Err("invalid_source_mass");
            }
        }
    }
    // For an unambiguous mass list, never accept omitted, merged, duplicated,
    // truncated or reordered source entries. This also grounds corrected names
    // in the right weight instead of relying on model-supplied amounts.
    let sources: Vec<_> = text
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mass_list = sources.iter().all(|source| {
        let lower = source.to_ascii_lowercase();
        stated_grams(source).is_some()
            && ![" and ", " with ", " plus ", " & "]
                .iter()
                .any(|separator| lower.contains(separator))
    });
    if mass_list
        && !sources
            .iter()
            .copied()
            .eq(result.items.iter().map(|item| item.source_text.trim()))
    {
        return Err("source_items_mismatch");
    }
    Ok(())
}

fn preserve_stated_masses(mut result: ModelResult) -> ModelResult {
    for item in &mut result.items {
        if let Some(grams) = stated_grams(&item.source_text) {
            item.amount = grams;
            item.unit = "g".into();
        }
    }
    result
}

#[derive(Serialize)]
pub struct FailureBody {
    message: &'static str,
    parsing: Option<ai::RequestTrace>,
}

type DescribeError = (StatusCode, Json<FailureBody>);

fn parsing_error(code: StatusCode, trace: ai::RequestTrace) -> DescribeError {
    let message = if code == StatusCode::SERVICE_UNAVAILABLE {
        "No usable AI credential for text parsing. Check Settings → AI. No catalogue matching or food decisions ran."
    } else if trace
        .attempts
        .iter()
        .any(|attempt| attempt.reason == Some("timeout"))
    {
        "Text parsing timed out before a complete response was received. Try a faster parser or configure a fallback in Settings → AI. No catalogue matching or food decisions ran."
    } else {
        "Text parsing did not return a valid food list. Inspect the attempts below and check the parser model in Settings → AI. No catalogue matching or food decisions ran."
    };
    (
        code,
        Json(FailureBody {
            message,
            parsing: Some(trace),
        }),
    )
}

#[cfg(test)]
use crate::ai_key::{Active, Provider};

pub async fn describe(
    state: Owner,
    Json(request): Json<Request>,
) -> Result<Json<Vec<Proposal>>, DescribeError> {
    let text = request.text.trim();
    if text.is_empty() || text.len() > 2000 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(FailureBody {
                message: "Enter a non-empty, short food description.",
                parsing: None,
            }),
        ));
    }
    proposals(state, text).await.map(Json)
}

/// Shared parser, catalogue matching, classifier and fallback for workbook jobs.
pub async fn proposals(state: Owner, text: &str) -> Result<Vec<Proposal>, DescribeError> {
    let parsed = ai::request(
        "describe",
        ai::RequestInput::Text {
            prompt: INSTRUCTIONS,
            text: text,
            image: None,
        },
        |result| validate_input(result, text),
    )
    .await;
    let result = preserve_stated_masses(
        parsed
            .result
            .map_err(|code| parsing_error(code, parsed.trace.clone()))?,
    );
    let mut proposals = match_items(state, result, |state, query, candidates| async move {
        crate::food_classifier::recommend(state, &query, &candidates).await
    })
    .await
    .map_err(|code| {
        (
            code,
            Json(FailureBody {
                message: "Could not finish catalogue matching. No diary entries were saved.",
                parsing: Some(parsed.trace.clone()),
            }),
        )
    })?;
    for proposal in &mut proposals {
        proposal.parsing = Some(parsed.trace.clone());
    }
    Ok(proposals)
}

/// Each parsed item gets its own database candidate list and independent
/// classifier decision. Only ranking changes; stated amounts are preserved.
async fn match_items<Fut>(
    state: Owner,
    result: ModelResult,
    mut recommend: impl FnMut(Owner, String, Vec<Food>) -> Fut,
) -> Result<Vec<Proposal>, StatusCode>
where
    Fut: std::future::Future<Output = Result<Recommendation, StatusCode>> + Send + 'static,
{
    let mut proposals: Vec<Proposal> = state
        .clone()
        .db(move |conn, user_id| {
            result
                .items
                .into_iter()
                .map(|item| {
                    let groups = foods::search_groups(
                        conn,
                        &foods::SearchQuery::new(user_id, &item.search, 5),
                    )?;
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
                        source_grams: stated_grams(&item.source_text),
                        source_text: item.source_text,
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
        if proposal.matches.is_empty() {
            continue;
        }
        let future = recommend(
            state.clone(),
            proposal.search.clone(),
            proposal.matches.clone(),
        );
        let semaphore = semaphore.clone();
        let user = state.user_id.to_string();
        decisions.spawn(crate::ai_debug::USER.scope(user, async move {
            let _permit = semaphore
                .acquire_owned()
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok::<_, StatusCode>((index, future.await))
        }));
    }
    while let Some(decision) = decisions.join_next().await {
        let (index, result) = decision.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
        let proposal = &mut proposals[index];
        let mut recommendation =
            result.unwrap_or_else(|_| Recommendation::skipped(ClassifierStatus::Failed));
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
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let food = |name: &str| {
            foods::insert_food(
                &conn,
                &foods::NewFood {
                    source: tracker_core::food::FoodSource::Cnf,
                    source_id: Some(name.into()),
                    name: name.into(),
                    brand: None,
                    aliases: None,
                    nutrients: vec![],
                    portions: vec![],
                    barcodes: vec![],
                },
            )
            .unwrap()
            .unwrap()
        };
        let egg_raw = food("Egg raw");
        let egg_boiled = food("Egg boiled");
        let banana_raw = food("Banana raw");
        let banana_dried = food("Banana dried");
        let state = Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        };
        let parsed = || ModelResult {
            items: vec![
                ModelItem {
                    search: "egg".into(),
                    amount: 2.0,
                    unit: "large".into(),
                    source_text: "two large eggs".into(),
                },
                ModelItem {
                    search: "banana".into(),
                    amount: 175.0,
                    unit: "g".into(),
                    source_text: "175g banana".into(),
                },
                ModelItem {
                    search: "nonexistent".into(),
                    amount: 1.0,
                    unit: "serving".into(),
                    source_text: "nonexistent".into(),
                },
            ],
        };
        let seen = Arc::new(Mutex::new(vec![]));
        let calls = seen.clone();
        let chosen_egg = egg_boiled.clone();
        let chosen_banana = banana_dried.clone();
        let proposals = match_items(state.clone(), parsed(), move |_, query, candidates| {
            let chosen = if query == "egg" {
                chosen_egg.clone()
            } else {
                chosen_banana.clone()
            };
            // The decision model receives only that food's catalogue options.
            assert_eq!(candidates.len(), 2);
            assert!(
                candidates
                    .iter()
                    .all(|food| food.name.to_lowercase().contains(&query))
            );
            assert!(candidates.iter().any(|food| food.id == chosen));
            calls.lock().unwrap().push(query);
            async move {
                Ok(Recommendation {
                    food_id: Some(chosen),
                    status: ClassifierStatus::Recommended,
                    trace: None,
                })
            }
        })
        .await
        .unwrap();
        assert_eq!(*seen.lock().unwrap(), ["egg", "banana"]);
        assert_eq!(proposals[0].matches[0].id, egg_boiled);
        assert_eq!(proposals[1].matches[0].id, banana_dried);
        assert_eq!(
            (proposals[0].amount, proposals[0].unit.as_str()),
            (2.0, "large")
        );
        assert_eq!(
            (proposals[1].amount, proposals[1].unit.as_str()),
            (175.0, "g")
        );
        assert_eq!(proposals[1].source_text, "175g banana");
        assert_eq!(proposals[1].source_grams, Some(175.0));
        assert_eq!(proposals[0].source_text, "two large eggs");
        assert_eq!(proposals[0].source_grams, None);
        assert!(proposals[2].matches.is_empty());
        assert_eq!(
            proposals[0].classifier.status,
            ClassifierStatus::Recommended
        );
        assert_eq!(
            proposals[2].classifier.status,
            ClassifierStatus::NoCandidates
        );
        for decision in [
            Err(StatusCode::BAD_GATEWAY),
            Ok(Recommendation::skipped(ClassifierStatus::Abstained)),
            Ok(Recommendation {
                food_id: Some("invented-id".into()),
                status: ClassifierStatus::Recommended,
                trace: None,
            }),
        ] {
            let proposals = match_items(state.clone(), parsed(), move |_, _, _| {
                let decision = decision.clone();
                async move { decision }
            })
            .await
            .unwrap();
            assert_eq!(proposals[0].matches[0].id, egg_raw);
            assert_eq!(proposals[1].matches[0].id, banana_raw);
        }
        assert_eq!(
            conn.query_row("SELECT count(*) FROM log_entries", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn item_decisions_overlap_but_are_bounded_and_keep_original_order() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'); INSERT INTO foods(id,source,name) VALUES ('egg','cnf','Egg');").unwrap();
        let state = Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        };
        let current = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let tracked = current.clone();
        let high = peak.clone();
        let mut next = 0;
        let proposals = match_items(
            state,
            ModelResult {
                items: (1..=7)
                    .map(|number| ModelItem {
                        search: "egg".into(),
                        amount: number as f64,
                        unit: "large".into(),
                        source_text: format!("{number} large eggs"),
                    })
                    .collect(),
            },
            move |_, _, _| {
                let current = tracked.clone();
                let peak = high.clone();
                next += 1;
                let delay = if next % 3 == 1 { 30 } else { 5 };
                async move {
                    let active = current.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(active, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                    current.fetch_sub(1, Ordering::SeqCst);
                    Ok(Recommendation {
                        food_id: Some("egg".into()),
                        status: ClassifierStatus::Recommended,
                        trace: None,
                    })
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(peak.load(Ordering::SeqCst), 3);
        assert_eq!(current.load(Ordering::SeqCst), 0);
        assert_eq!(
            proposals
                .iter()
                .map(|proposal| proposal.amount)
                .collect::<Vec<_>>(),
            [1., 2., 3., 4., 5., 6., 7.]
        );
        assert!(
            proposals
                .iter()
                .all(|proposal| proposal.classifier.status == ClassifierStatus::Recommended)
        );
    }

    #[test]
    fn never_silently_replaces_a_missing_unit_or_changes_stated_amounts() {
        let mut result: ModelResult = serde_json::from_value(serde_json::json!({"items":[
            {"search":"egg", "amount":2, "unit":""},
            {"search":"sourdough bread", "amount":1, "unit":""},
            {"search":"butter", "amount":15, "unit":"g"},
            {"search":"ketchup", "amount":1, "unit":"tbsp"},
        ]}))
        .unwrap();
        assert_eq!(validate(&result), Err("empty_unit"));
        result.items[0].unit = "piece".into();
        assert_eq!(validate(&result), Err("empty_unit"));
        result.items[1].unit = "slice".into();
        assert_eq!(validate(&result), Ok(()));
        assert_eq!(
            result
                .items
                .iter()
                .map(|item| item.amount)
                .collect::<Vec<_>>(),
            [2., 1., 15., 1.]
        );
        result.items[0].unit = " \n ".into();
        assert_eq!(validate(&result), Err("empty_unit"));
        result.items[0].unit = "piece".into();
        result.items[0].amount = 0.0;
        assert_eq!(validate(&result), Err("invalid_amount"));
        let missing: ModelResult = serde_json::from_value(serde_json::json!({"items":[
            {"search":"egg", "amount":2}
        ]}))
        .unwrap();
        assert_eq!(validate(&missing), Err("empty_unit"));
    }

    const MASS_DESCRIPTION: &str = "150g foccacia, 70g fried mortadella, 10g dijon, 10g homemade mayonnaise, 20g arugula, 40g provolone";

    fn wrong_mass_proposal() -> ModelResult {
        ModelResult {
            items: MASS_DESCRIPTION
                .split(", ")
                .map(|source| ModelItem {
                    search: source.split_once(' ').unwrap().1.into(),
                    amount: 1.0,
                    unit: "piece".into(),
                    source_text: source.into(),
                })
                .collect(),
        }
    }

    #[test]
    fn explicit_mass_list_is_authoritative_even_when_the_model_returns_one_piece() {
        let mut result = wrong_mass_proposal();
        // Food-name normalization is independent of the original amount/text.
        result.items[0].search = "focaccia".into();
        assert_eq!(validate_input(&result, MASS_DESCRIPTION), Ok(()));
        let result = preserve_stated_masses(result);
        assert_eq!(
            result
                .items
                .iter()
                .map(|item| item.amount)
                .collect::<Vec<_>>(),
            [150., 70., 10., 10., 20., 40.]
        );
        assert!(result.items.iter().all(|item| item.unit == "g"));
        assert_eq!(result.items[0].source_text, "150g foccacia");
        assert_eq!(result.items[0].search, "focaccia");
    }

    #[test]
    fn mass_sources_must_cover_the_original_list_exactly() {
        let mut result = wrong_mass_proposal();
        result.items[0].source_text.clear();
        assert_eq!(
            validate_input(&result, MASS_DESCRIPTION),
            Err("missing_source_text")
        );
        result.items[0].source_text = "150g focaccia".into();
        assert_eq!(
            validate_input(&result, MASS_DESCRIPTION),
            Err("source_text_not_in_input")
        );
        result.items[0].source_text = "foccacia".into();
        assert_eq!(
            validate_input(&result, MASS_DESCRIPTION),
            Err("source_items_mismatch")
        );
        let mut result = wrong_mass_proposal();
        result.items.pop();
        assert_eq!(
            validate_input(&result, MASS_DESCRIPTION),
            Err("source_items_mismatch")
        );
        let mut result = wrong_mass_proposal();
        result.items.swap(0, 1);
        assert_eq!(
            validate_input(&result, MASS_DESCRIPTION),
            Err("source_items_mismatch")
        );
        let mut result = wrong_mass_proposal();
        result.items[1].source_text = result.items[0].source_text.clone();
        assert_eq!(
            validate_input(&result, MASS_DESCRIPTION),
            Err("source_items_mismatch")
        );
    }

    #[test]
    fn explicit_mass_units_are_scaled_without_guessing_household_weights() {
        for (source, grams) in [
            ("150g bread", 150.),
            ("70 G mortadella", 70.),
            ("10 grams dijon", 10.),
            (".5kg flour", 500.),
            ("2 ounces cheese", 56.69904625),
            ("1 lb meat", 453.59237),
        ] {
            assert_eq!(stated_grams(source), Some(grams));
        }
        for source in [
            "2 eggs",
            "1 piece bread",
            "10ml dijon",
            "150g",
            "150garlic cloves",
            "bread (150g)",
        ] {
            assert_eq!(stated_grams(source), None);
        }
        let result: ModelResult = serde_json::from_value(serde_json::json!({"items":[
            {"search":"egg","amount":2,"unit":"piece","source_text":"two eggs"},
            {"search":"bread","amount":1,"unit":"slice","source_text":"a slice of bread"}
        ]}))
        .unwrap();
        assert_eq!(
            validate_input(&result, "two eggs and a slice of bread"),
            Ok(())
        );
        let result = preserve_stated_masses(result);
        assert_eq!(
            (result.items[0].amount, result.items[0].unit.as_str()),
            (2., "piece")
        );
        let prose: ModelResult = serde_json::from_value(serde_json::json!({"items":[
            {"search":"rice","amount":1,"unit":"piece","source_text":"150g rice"},
            {"search":"chicken","amount":1,"unit":"piece","source_text":"100g chicken"}
        ]}))
        .unwrap();
        assert_eq!(validate_input(&prose, "150g rice and 100g chicken"), Ok(()));
        let prose = preserve_stated_masses(prose);
        assert_eq!(
            prose
                .items
                .iter()
                .map(|item| item.amount)
                .collect::<Vec<_>>(),
            [150., 100.]
        );
        let result = wrong_mass_proposal();
        let text = MASS_DESCRIPTION.replace(", ", ";\n");
        assert_eq!(validate_input(&result, &text), Ok(()));
        let invalid: ModelResult = serde_json::from_value(serde_json::json!({"items":[
            {"search":"bread","amount":1,"unit":"g","source_text":"0g bread"}
        ]}))
        .unwrap();
        assert_eq!(
            validate_input(&invalid, "0g bread"),
            Err("invalid_source_mass")
        );
    }

    #[tokio::test]
    async fn ungrounded_mass_sources_trigger_fallback_instead_of_succeeding() {
        use crate::ai_key::{ModelSelection, PlannedAttempt};
        let app = Router::new().route("/", post(|Json(body): Json<serde_json::Value>| async move {
            let source = if body["model"] == "bad_source" { "foccacia" } else { "150g foccacia" };
            let content = serde_json::json!({"items":[{"search":"focaccia","amount":1,"unit":"piece","source_text":source}]});
            Json(serde_json::json!({"choices":[{"message":{"content":content.to_string()}}]}))
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let attempt = |model: &str, fallback| PlannedAttempt {
            selection: ModelSelection {
                provider: Provider::Openrouter,
                model: model.into(),
            },
            credential: Some(Active {
                id: "parser".into(),
                provider: Provider::Openrouter,
                secret: "secret".into(),
                model: model.into(),
            }),
            fallback,
        };
        let result = ai::fixtures::execute(
            "describe",
            vec![attempt("bad_source", false), attempt("backup", true)],
            ai::RequestInput::Text {
                prompt: INSTRUCTIONS,
                text: "150g foccacia",
                image: None,
            },
            |result| validate_input(result, "150g foccacia"),
            |_| url.clone(),
        )
        .await;
        assert_eq!(
            result.trace.attempts[0].validation_error,
            Some("source_items_mismatch")
        );
        assert_eq!(result.trace.attempts[1].outcome, "succeeded");
        let result = preserve_stated_masses(result.result.unwrap());
        assert_eq!(
            (result.items[0].amount, result.items[0].unit.as_str()),
            (150., "g")
        );
        server.abort();
    }

    #[tokio::test]
    async fn empty_units_explain_fallback_and_all_failed_attempts_remain_visible() {
        use crate::ai_key::{ModelSelection, PlannedAttempt};
        use std::sync::{Arc, Mutex};
        let calls = Arc::new(Mutex::new(vec![]));
        let seen = calls.clone();
        let app = Router::new().route("/", post(move |Json(body): Json<serde_json::Value>| {
            let seen = seen.clone();
            async move {
                let model = body["model"].as_str().unwrap();
                seen.lock().unwrap().push(model.to_owned());
                let content = if model == "missing_unit" {
                    serde_json::json!({"items":[{"search":"egg","amount":2,"unit":""}]})
                } else {
                    serde_json::json!({"items":[{"search":"egg","amount":2,"unit":"piece"},
                        {"search":"sourdough bread","amount":1,"unit":"slice"}]})
                };
                Json(serde_json::json!({"id":"gen-parser", "choices":[{"message":{"content":content.to_string()}}]}))
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let attempt = |model: &str, fallback: bool| PlannedAttempt {
            selection: ModelSelection {
                provider: Provider::Openrouter,
                model: model.into(),
            },
            credential: Some(Active {
                id: "parser".into(),
                provider: Provider::Openrouter,
                secret: "secret".into(),
                model: model.into(),
            }),
            fallback,
        };
        let result: ai::TracedResult<ModelResult> = ai::fixtures::execute(
            "describe",
            vec![attempt("missing_unit", false), attempt("backup", true)],
            ai::RequestInput::Text {
                prompt: INSTRUCTIONS,
                text: "two eggs and a slice of sourdough bread",
                image: None,
            },
            validate,
            |_| url.clone(),
        )
        .await;
        assert_eq!(*calls.lock().unwrap(), ["missing_unit", "backup"]);
        assert_eq!(result.result.unwrap().items[0].amount, 2.0);
        assert_eq!(result.trace.attempts[0].reason, Some("invalid_proposal"));
        assert_eq!(
            result.trace.attempts[0].validation_error,
            Some("empty_unit")
        );
        let report = serde_json::to_value(&result.trace).unwrap();
        assert_eq!(report["attempts"][0]["http_status"], 200);
        assert_eq!(report["attempts"][1]["outcome"], "succeeded");
        let result = ai::fixtures::execute(
            "describe",
            vec![attempt("missing_unit", false)],
            ai::RequestInput::Text {
                prompt: INSTRUCTIONS,
                text: "two eggs",
                image: None,
            },
            validate,
            |_| url.clone(),
        )
        .await;
        let (_, Json(failure)) = parsing_error(result.result.err().unwrap(), result.trace);
        assert!(
            failure
                .message
                .contains("No catalogue matching or food decisions ran")
        );
        assert_eq!(
            failure.parsing.unwrap().attempts[0].validation_error,
            Some("empty_unit")
        );
        calls.lock().unwrap().clear();
        let result = ai::fixtures::execute(
            "describe",
            vec![attempt("valid_primary", false), attempt("backup", true)],
            ai::RequestInput::Text {
                prompt: INSTRUCTIONS,
                text: "two eggs",
                image: None,
            },
            validate,
            |_| url.clone(),
        )
        .await;
        assert!(result.result.is_ok());
        assert_eq!(*calls.lock().unwrap(), ["valid_primary"]);
        server.abort();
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
            let result = ai::fixtures::execute::<ModelResult>(
                "test",
                ai::fixtures::plan(vec![active.clone()]),
                ai::RequestInput::Text {
                    prompt: INSTRUCTIONS,
                    text: "two bananas",
                    image: None,
                },
                |_| Ok(()),
                |_| url.clone(),
            )
            .await
            .result
            .unwrap();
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
            let result = ai::fixtures::execute::<ModelResult>(
                "test",
                ai::fixtures::plan(vec![active.clone()]),
                ai::RequestInput::Text {
                    prompt: INSTRUCTIONS,
                    text: "an egg",
                    image: None,
                },
                |_| Ok(()),
                |_| format!("{url}/{path}"),
            )
            .await
            .result
            .unwrap();
            assert_eq!(result.items[0].search, "egg");
        }
    }
}
