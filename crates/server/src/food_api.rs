//! Catalogue search, barcode lookup, favorites, detail and usage transport.
use crate::request_context::no_content_or_not_found;
use crate::{AppState, Owner, off};
use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};
use tracker_db::foods;

#[derive(Clone, Serialize)]
pub(crate) struct Food {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) brand: Option<String>,
    pub(crate) source: String,
}

impl From<foods::FoodSummary> for Food {
    fn from(food: foods::FoodSummary) -> Self {
        let name = display_name(&food.name, &food.source);
        Self {
            id: food.id,
            name,
            brand: food.brand,
            source: food.source,
        }
    }
}

/// Leave canonical names untouched; only format uppercase USDA display text.
fn display_name(name: &str, source: &str) -> String {
    if source != "usda"
        || !name.chars().any(char::is_alphabetic)
        || !name
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(|c| c.is_uppercase())
    {
        return name.into();
    }
    let mut start = true;
    let mut formatted = String::new();
    for c in name.chars() {
        if c.is_alphabetic() {
            if start {
                formatted.extend(c.to_uppercase());
            } else {
                formatted.extend(c.to_lowercase());
            }
            start = false;
        } else {
            formatted.push(c);
            if c.is_whitespace() || matches!(c, ',' | '-' | '/' | '(') {
                start = true;
            }
        }
    }
    formatted
}

#[derive(Serialize)]
struct SearchResponse {
    custom: Vec<Food>,
    common: Vec<Food>,
    branded: Vec<Food>,
    usage: std::collections::HashMap<String, (u64, u64, Option<String>)>,
    /// Per-100 g core macros of the returned foods, so result rows need no
    /// detail request each.
    macros: std::collections::HashMap<String, Vec<NutrientAmount>>,
}

impl SearchResponse {
    fn new(
        found: foods::SearchGroups,
        macros: std::collections::HashMap<String, Vec<(String, f64)>>,
    ) -> Self {
        let amounts = |values: Vec<(String, f64)>| {
            values
                .into_iter()
                .map(|(key, amount_per_100g)| NutrientAmount {
                    key,
                    amount_per_100g,
                })
                .collect()
        };
        Self {
            custom: found.custom.into_iter().map(Food::from).collect(),
            common: found.common.into_iter().map(Food::from).collect(),
            branded: found.branded.into_iter().map(Food::from).collect(),
            usage: found.usage,
            macros: macros
                .into_iter()
                .map(|(id, values)| (id, amounts(values)))
                .collect(),
        }
    }
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    limit: Option<usize>,
    sources: Option<String>,
    time: Option<String>,
    complete_macros: Option<bool>,
}

const SEARCH_SOURCES: [&str; 6] = ["usda", "cnf", "off", "custom", "recipe", "import"];

/// A validated search request. Sources keep the caller's order; omitted
/// sources mean all of them.
struct Search {
    text: String,
    limit: usize,
    sources: Vec<String>,
    minute: Option<u16>,
    complete_macros: bool,
}

impl TryFrom<SearchParams> for Search {
    type Error = StatusCode;
    fn try_from(params: SearchParams) -> Result<Self, StatusCode> {
        let minute = params
            .time
            .as_deref()
            .map(|time| tracker_db::diary::clock_minute(time).ok_or(StatusCode::BAD_REQUEST))
            .transpose()?;
        let sources: Vec<String> = match params.sources {
            Some(list) => list
                .split(',')
                .filter(|source| !source.is_empty())
                .map(str::to_owned)
                .collect(),
            None => SEARCH_SOURCES.map(str::to_owned).to_vec(),
        };
        if sources
            .iter()
            .any(|source| !SEARCH_SOURCES.contains(&source.as_str()))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(Self {
            text: params.q,
            limit: params.limit.unwrap_or(20).clamp(1, 50),
            sources,
            minute,
            complete_macros: params.complete_macros.unwrap_or(false),
        })
    }
}

type SearchFn = fn(
    &tracker_db::rusqlite::Connection,
    &foods::SearchQuery<'_>,
) -> tracker_db::rusqlite::Result<foods::SearchGroups>;

/// Runs one search; a superseded search the browser aborts stops early.
/// An explicitly empty source list finds nothing rather than everything.
async fn respond(
    state: Owner,
    params: SearchParams,
    run: SearchFn,
) -> Result<Json<SearchResponse>, StatusCode> {
    let search = Search::try_from(params)?;
    let (found, macros) = state
        .interruptible_db(move |conn, user_id| {
            let sources: Vec<&str> = search.sources.iter().map(String::as_str).collect();
            if sources.is_empty() {
                return Ok(Default::default());
            }
            let found = run(
                conn,
                &foods::SearchQuery {
                    sources: &sources,
                    minute: search.minute,
                    complete_macros: search.complete_macros,
                    ..foods::SearchQuery::new(user_id, &search.text, search.limit)
                },
            )?;
            let ids: Vec<&str> = [&found.custom, &found.common, &found.branded]
                .into_iter()
                .flatten()
                .map(|food| food.id.as_str())
                .collect();
            let macros = foods::core_macros(conn, &ids)?;
            Ok((found, macros))
        })
        .await?;
    Ok(Json(SearchResponse::new(found, macros)))
}

/// Personal and catalogue foods together, history first.
async fn search(
    state: Owner,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>, StatusCode> {
    respond(state, params, |conn, search| {
        foods::search_each_source(conn, search, search.sources)
    })
    .await
}

/// The owner's logged, favourited and own foods only: fast for any text.
async fn search_personal(
    state: Owner,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>, StatusCode> {
    respond(state, params, tracker_db::personal_search::search).await
}

/// Reference catalogue foods only, ranked by text without history.
async fn search_catalogue(
    state: Owner,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>, StatusCode> {
    respond(state, params, tracker_db::catalogue_search::search).await
}

async fn list_hidden_search_foods(state: Owner) -> Result<Json<Vec<String>>, StatusCode> {
    Ok(Json(
        state
            .db(move |conn, user_id| foods::hidden_search_ids(conn, user_id))
            .await?,
    ))
}

async fn hide_search_food(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| foods::hide_search_food(conn, user_id, &id))
            .await?,
    )
}

async fn restore_search_food(
    state: Owner,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| foods::restore_search_food(conn, user_id, &id))
            .await?,
    )
}

async fn restore_search_foods(state: Owner) -> Result<StatusCode, StatusCode> {
    state
        .db(move |conn, user_id| foods::restore_search_foods(conn, user_id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_favorites(state: Owner) -> Result<Json<Vec<String>>, StatusCode> {
    Ok(Json(
        state
            .db(move |conn, user_id| foods::favorite_ids(conn, user_id))
            .await?,
    ))
}

async fn add_favorite(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    favorite(state, id, true).await
}
async fn remove_favorite(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    favorite(state, id, false).await
}
async fn favorite(state: Owner, id: String, value: bool) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| foods::set_favorite(conn, user_id, &id, value))
            .await?,
    )
}

async fn barcode(state: Owner, Path(code): Path<String>) -> Result<Json<Vec<Food>>, StatusCode> {
    let base_url = std::env::var("TRACKER_OFF_BASE_URL")
        .unwrap_or_else(|_| "https://world.openfoodfacts.org/api/v2/product".into());
    barcode_with_source(state, code, &base_url).await
}

async fn barcode_with_source(
    state: Owner,
    code: String,
    base_url: &str,
) -> Result<Json<Vec<Food>>, StatusCode> {
    let candidates = tracker_core::barcode::lookup_candidates(&code);
    if candidates.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let local_candidates = candidates.clone();
    let found = state
        .clone()
        .db(move |conn, user_id| {
            let mut result = Vec::new();
            for candidate in local_candidates {
                for food in foods::barcode_matches_for_user(conn, user_id, &candidate)? {
                    if !result
                        .iter()
                        .any(|existing: &foods::FoodSummary| existing.id == food.id)
                    {
                        result.push(food);
                    }
                }
            }
            result.sort_by_key(|food| match food.source.as_str() {
                "custom" => 0,
                "off" => 1,
                _ => 2,
            });
            Ok(result)
        })
        .await?;
    if !found.is_empty() {
        return Ok(Json(found.into_iter().map(Food::from).collect()));
    }
    let scanned: String = code.chars().filter(char::is_ascii_digit).collect();
    let Some(product) = off::lookup(&scanned, base_url)
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
    else {
        return Ok(Json(vec![]));
    };
    if !product
        .barcodes
        .iter()
        .any(|gtin| candidates.contains(gtin))
    {
        return Ok(Json(vec![]));
    }
    let found = state
        .db(move |conn, user_id| {
            let gtin = &product.barcodes[0];
            let inserted = foods::insert_food(conn, &product)?;
            if let Some(id) = inserted {
                Ok(vec![foods::FoodSummary {
                    id,
                    name: product.name,
                    brand: product.brand,
                    source: product.source.as_str().into(),
                }])
            } else {
                foods::barcode_matches_for_user(conn, user_id, gtin)
            }
        })
        .await?;
    Ok(Json(found.into_iter().map(Food::from).collect()))
}

#[derive(Serialize)]
struct Portion {
    id: String,
    name: String,
    grams: f64,
    is_label_serving: bool,
}

#[derive(Serialize)]
struct NutrientDefinition {
    key: &'static str,
    name: &'static str,
    unit: &'static str,
}

async fn nutrient_definitions() -> Json<Vec<NutrientDefinition>> {
    Json(
        tracker_core::nutrients::NUTRIENTS
            .iter()
            .map(|n| NutrientDefinition {
                key: n.key,
                name: n.name,
                unit: n.unit.symbol(),
            })
            .collect(),
    )
}

#[derive(Serialize)]
struct NutrientAmount {
    key: String,
    amount_per_100g: f64,
}

#[derive(Serialize)]
struct FoodDetail {
    portion_reference: Option<tracker_db::custom_foods::PortionReference>,
    name: String,
    brand: Option<String>,
    barcodes: Vec<String>,
    portions: Vec<Portion>,
    default_portion_id: String,
    default_quantity: f64,
    nutrients: Vec<NutrientAmount>,
}

#[derive(Deserialize)]
struct FoodDetailParams {
    time: Option<String>,
}

async fn food_detail(
    state: Owner,
    Path(id): Path<String>,
    Query(params): Query<FoodDetailParams>,
) -> Result<Json<FoodDetail>, StatusCode> {
    let minute = params
        .time
        .as_deref()
        .map(|time| tracker_db::diary::clock_minute(time).ok_or(StatusCode::BAD_REQUEST))
        .transpose()?;
    let detail = state
        .db(move |conn, user_id| {
            let Some(foods::DetailMetadata {
                name,
                brand,
                portion_reference: reference,
            }) = foods::detail_metadata(conn, user_id, &id)?
            else {
                return Ok(None);
            };
            let portion_reference = reference
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(|_| tracker_db::rusqlite::Error::InvalidQuery)?;
            let portions = loggable_portions(conn, &id)?;
            let nutrients = foods::nutrients(conn, &id)?
                .into_iter()
                .map(|(key, amount_per_100g)| NutrientAmount {
                    key,
                    amount_per_100g,
                })
                .collect();
            let (default_portion_id, default_quantity) =
                default_amount(conn, user_id, &id, minute)?;
            let barcodes = foods::barcodes(conn, &id)?;
            Ok(Some(FoodDetail {
                portion_reference,
                name,
                brand,
                barcodes,
                portions,
                default_portion_id,
                default_quantity,
                nutrients,
            }))
        })
        .await?;
    detail.map(Json).ok_or(StatusCode::NOT_FOUND)
}

#[derive(Serialize)]
struct RecentFood {
    #[serde(flatten)]
    food: Food,
    near_time: bool,
    portions: Vec<Portion>,
    default_portion_id: String,
    default_quantity: f64,
    /// Recorded per-100 g core macros; unrecorded values are absent.
    macros: Vec<NutrientAmount>,
}

#[derive(Deserialize)]
struct RecentParams {
    time: String,
}

const RECENT_LIMIT: usize = 30;

/// Foods to re-log at the caller's local clock `time` (see
/// `diary::recent_foods`), each with the serving and quantity its detail
/// view would offer and its core macros, so it can be shown and queued
/// without another request.
async fn recent_foods(
    state: Owner,
    Query(params): Query<RecentParams>,
) -> Result<Json<Vec<RecentFood>>, StatusCode> {
    let minute = tracker_db::diary::clock_minute(&params.time).ok_or(StatusCode::BAD_REQUEST)?;
    let now = chrono::Utc::now();
    let recent = state
        .db(move |conn, user_id| {
            let recent = tracker_db::diary::recent_foods(conn, user_id, now, minute, RECENT_LIMIT)?;
            let ids: Vec<&str> = recent
                .iter()
                .map(|recent| recent.food.id.as_str())
                .collect();
            let mut macros = foods::core_macros(conn, &ids)?;
            recent
                .into_iter()
                .map(|recent| {
                    let id = &recent.food.id;
                    let portions = loggable_portions(conn, id)?;
                    let (default_portion_id, default_quantity) =
                        default_amount(conn, user_id, id, Some(minute))?;
                    let macros = macros
                        .remove(id)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(key, amount_per_100g)| NutrientAmount {
                            key,
                            amount_per_100g,
                        })
                        .collect();
                    Ok(RecentFood {
                        food: recent.food.into(),
                        near_time: recent.near_time,
                        portions,
                        default_portion_id,
                        default_quantity,
                        macros,
                    })
                })
                .collect()
        })
        .await?;
    Ok(Json(recent))
}

/// A food's stored portions followed by the virtual 1 g, 1 oz and 100 g.
fn loggable_portions(
    conn: &tracker_db::rusqlite::Connection,
    id: &str,
) -> tracker_db::rusqlite::Result<Vec<Portion>> {
    let mut portions: Vec<_> = foods::portions(conn, id)?
        .into_iter()
        .map(|p| Portion {
            id: p.id,
            name: p.name,
            grams: p.grams,
            is_label_serving: p.is_label_serving,
        })
        .collect();
    portions.push(Portion {
        id: foods::GRAMS_1_ID.into(),
        name: "1 g".into(),
        grams: 1.0,
        is_label_serving: false,
    });
    portions.push(Portion {
        id: foods::OUNCES_1_ID.into(),
        name: "1 oz".into(),
        grams: tracker_core::units::FoodUnit::Ounce
            .to_grams(1.0, None)
            .unwrap(),
        is_label_serving: false,
    });
    portions.push(Portion {
        id: foods::GRAMS_100_ID.into(),
        name: "100 g".into(),
        grams: 100.0,
        is_label_serving: false,
    });
    Ok(portions)
}

/// The serving and quantity to offer: the last use near `minute` (else the
/// latest), otherwise the food's default serving.
fn default_amount(
    conn: &tracker_db::rusqlite::Connection,
    user_id: &str,
    id: &str,
    minute: Option<u16>,
) -> tracker_db::rusqlite::Result<(String, f64)> {
    let usage = tracker_db::diary::last_used(
        conn,
        &tracker_db::diary::UsageQuery {
            minute,
            ..tracker_db::diary::UsageQuery::latest(user_id, id)
        },
    )?;
    let portion_id = foods::default_portion_for_usage(
        conn,
        id,
        usage.as_ref().map(|usage| usage.portion_id.as_str()),
    )?
    .map_or_else(|| foods::GRAMS_1_ID.into(), |p| p.id);
    let quantity = usage.filter(|usage| usage.portion_id == portion_id).map_or(
        if portion_id == foods::GRAMS_1_ID {
            100.0
        } else {
            1.0
        },
        |usage| usage.quantity,
    );
    Ok((portion_id, quantity))
}

/// Reject client dates that disagree with the timestamp and IANA zone.
/// The local date is fixed at entry time and never reinterpreted later.
#[derive(Deserialize)]
struct UsageParams {
    ids: String,
}

async fn food_usage(
    state: Owner,
    Query(params): Query<UsageParams>,
) -> Result<Json<std::collections::BTreeMap<String, Option<tracker_db::diary::LastUsed>>>, StatusCode>
{
    let ids: Vec<String> = params.ids.split(',').map(str::to_owned).collect();
    if ids.len() > 500 || ids.iter().any(|id| id.is_empty() || id.len() > 100) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(Json(
        state
            .db(move |conn, user_id| {
                ids.into_iter()
                    .map(|id| {
                        tracker_db::diary::last_used(
                            conn,
                            &tracker_db::diary::UsageQuery::latest(user_id, &id),
                        )
                        .map(|usage| (id, usage))
                    })
                    .collect()
            })
            .await?,
    ))
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/nutrients", get(nutrient_definitions))
        .route("/api/v1/foods/search", get(search))
        .route("/api/v1/foods/search/personal", get(search_personal))
        .route("/api/v1/foods/search/catalogue", get(search_catalogue))
        .route(
            "/api/v1/foods/search/hidden",
            get(list_hidden_search_foods).delete(restore_search_foods),
        )
        .route(
            "/api/v1/foods/search/hidden/{id}",
            axum::routing::put(hide_search_food).delete(restore_search_food),
        )
        .route("/api/v1/favorites", get(list_favorites))
        .route(
            "/api/v1/favorites/{id}",
            axum::routing::put(add_favorite).delete(remove_favorite),
        )
        .route("/api/v1/foods/barcode/{code}", get(barcode))
        .route("/api/v1/foods/{id}", get(food_detail))
        .route("/api/v1/foods/usage", get(food_usage))
        .route("/api/v1/foods/recent", get(recent_foods))
}

#[cfg(test)]
mod tests {
    use super::{barcode_with_source, display_name, nutrient_definitions};
    use crate::Owner;
    use axum::{Json, Router, routing::get};
    use std::sync::Arc;
    #[test]
    fn formats_only_uppercase_usda_names_for_display() {
        assert_eq!(
            display_name("EGG, CHICKEN, RAW", "usda"),
            "Egg, Chicken, Raw"
        );
        assert_eq!(display_name("SOURDOUGH-BREAD", "usda"), "Sourdough-Bread");
        assert_eq!(
            display_name("Kellogg's Corn Flakes", "off"),
            "Kellogg's Corn Flakes"
        );
        assert_eq!(display_name("iPhone BAR", "usda"), "iPhone BAR");
    }
    #[tokio::test]
    async fn undo_ignore_restores_only_the_requested_food_for_the_authenticated_owner() {
        use axum::{
            body::Body,
            http::{Request, StatusCode},
        };
        use tower::ServiceExt;
        let (_dir, database, conn) = crate::fixtures::database(&["user", "other"]);
        conn.execute_batch("INSERT INTO foods(id,user_id,source,name) VALUES
            ('a','user','import','Bread'),('b','user','custom','Butter'),('foreign','other','custom','Foreign');
            INSERT INTO hidden_search_foods(user_id,food_id) VALUES
            ('user','a'),('user','b'),('other','foreign');").unwrap();
        let router = crate::request_context::fixture_app(Owner {
            database: database.into(),
            user_id: "user".into(),
        });
        for (id, status) in [
            ("foreign", StatusCode::NOT_FOUND),
            ("missing", StatusCode::NOT_FOUND),
            ("a", StatusCode::NO_CONTENT),
            ("a", StatusCode::NO_CONTENT),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("DELETE")
                        .uri(format!("/api/v1/foods/search/hidden/{id}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status);
        }
        assert_eq!(
            tracker_db::foods::hidden_search_ids(&conn, "user").unwrap(),
            vec!["b"]
        );
        assert_eq!(
            tracker_db::foods::hidden_search_ids(&conn, "other").unwrap(),
            vec!["foreign"]
        );
        assert_eq!(tracker_db::library::foods(&conn, "user").unwrap().len(), 2);
        assert_eq!(
            tracker_db::foods::search_groups(
                &conn,
                &tracker_db::foods::SearchQuery::new("user", "Bread", 10)
            )
            .unwrap()
            .custom[0]
                .id,
            "a"
        );
    }

    #[tokio::test]
    async fn personal_and_catalogue_searches_split_owned_history_from_the_catalogue() {
        use axum::{
            body::Body,
            http::{Request, StatusCode},
        };
        use serde_json::Value;
        use tower::ServiceExt;
        let (_dir, database, conn) = crate::fixtures::database(&["user", "other"]);
        conn.execute_batch(
            "INSERT INTO foods(id,user_id,source,name) VALUES
            ('logged',NULL,'cnf','Banana, raw'),('catalogue',NULL,'off','Banana chips'),
            ('own','user','custom','Banana smoothie'),('foreign','other','custom','Banana muffin');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','user','logged',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
            INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g)
            VALUES ('logged','protein',1.1),('logged','sodium',1);",
        )
        .unwrap();
        let router = crate::request_context::fixture_app(Owner {
            database: database.into(),
            user_id: "user".into(),
        });
        let get = |uri: &'static str| {
            let router = router.clone();
            async move {
                let response = router
                    .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                    .await
                    .unwrap();
                let status = response.status();
                let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                    .await
                    .unwrap();
                (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
            }
        };
        let ids = |body: &Value| -> Vec<String> {
            ["custom", "common", "branded"]
                .into_iter()
                .flat_map(|group| body[group].as_array().unwrap().clone())
                .map(|food| food["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let (status, personal) = get("/api/v1/foods/search/personal?q=ban&time=12:00").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ids(&personal), ["own", "logged"]);
        assert_eq!(personal["usage"]["logged"][0], 1);
        let (status, catalogue) = get("/api/v1/foods/search/catalogue?q=ban&time=12:00").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ids(&catalogue), ["logged", "catalogue"]);
        assert_eq!(catalogue["usage"], serde_json::json!({}));
        assert_eq!(
            catalogue["macros"]["logged"],
            serde_json::json!([{"key": "protein", "amount_per_100g": 1.1}])
        );
        assert!(catalogue["macros"].get("catalogue").is_none());
        let (_, nothing) = get("/api/v1/foods/search/personal?q=ban&sources=").await;
        assert!(ids(&nothing).is_empty());
        for uri in [
            "/api/v1/foods/search/personal?q=ban&sources=bogus",
            "/api/v1/foods/search/catalogue?q=ban&time=25:00",
        ] {
            assert_eq!(get(uri).await.0, StatusCode::BAD_REQUEST, "{uri}");
        }
    }

    #[tokio::test]
    async fn barcode_miss_is_cached_from_open_food_facts() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        tracker_db::open(&database).unwrap();
        let state = Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        };
        let remote = Router::new().route(
            "/api/v2/product/06407014.json",
            get(|| async {
                Json(serde_json::json!({"status":1,"product":{
                    "code":"06407014","product_name":"All-Bran Buds","brands":"Kellogg's",
                    "serving_size":"1 serving (30 g)","serving_quantity":30,
                    "nutriments":{"energy-kcal_100g":250,"sodium_100g":0.2}
                }}))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api/v2/product", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, remote).await.unwrap() });
        let result = barcode_with_source(state.clone(), "06407014".into(), &base)
            .await
            .unwrap()
            .0;
        assert_eq!(result[0].name, "All-Bran Buds");
        server.abort();
        let cached = barcode_with_source(state, "06407014".into(), &base)
            .await
            .unwrap()
            .0;
        assert_eq!(
            cached[0].id, result[0].id,
            "second lookup must not use the network"
        );
    }
    #[tokio::test]
    async fn exposes_label_nutrient_units() {
        let response = nutrient_definitions().await.0;
        assert!(
            response
                .iter()
                .any(|n| n.key == "energy" && n.unit == "kcal")
        );
        assert!(response.iter().any(|n| n.key == "sodium" && n.unit == "mg"));
        assert!(
            response
                .iter()
                .any(|n| n.key == "vitamin_d" && n.unit == "µg")
        );
    }
}
