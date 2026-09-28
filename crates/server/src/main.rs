//! Read-only food API; every SQLite operation runs off the async executor.

use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};
use tracker_db::{foods, rusqlite::Connection};

#[derive(Clone)]
struct AppState {
    database: Arc<PathBuf>,
}

#[derive(Serialize)]
struct Food {
    id: String,
    name: String,
    brand: Option<String>,
    source: String,
}

impl From<foods::FoodSummary> for Food {
    fn from(food: foods::FoodSummary) -> Self {
        Self { id: food.id, name: food.name, brand: food.brand, source: food.source }
    }
}

#[derive(Serialize)]
struct SearchResponse {
    custom: Vec<Food>,
    common: Vec<Food>,
    branded: Vec<Food>,
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    limit: Option<usize>,
}

// Open one connection per blocking request; SQLite WAL allows concurrent
// readers while imports write. No connection crosses an async suspension.
async fn with_db<T: Send + 'static>(
    state: AppState,
    query: impl FnOnce(&Connection) -> tracker_db::rusqlite::Result<T> + Send + 'static,
) -> Result<T, StatusCode> {
    tokio::task::spawn_blocking(move || {
        let conn = tracker_db::open(&state.database)?;
        query(&conn)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn search(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>, StatusCode> {
    let limit = params.limit.unwrap_or(20).clamp(1, 50);
    let found = with_db(state, move |conn| foods::search_groups(conn, &params.q, limit)).await?;
    Ok(Json(SearchResponse {
        custom: found.custom.into_iter().map(Food::from).collect(),
        common: found.common.into_iter().map(Food::from).collect(),
        branded: found.branded.into_iter().map(Food::from).collect(),
    }))
}

async fn barcode(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<Vec<Food>>, StatusCode> {
    let candidates = tracker_core::barcode::lookup_candidates(&code);
    if candidates.is_empty() { return Err(StatusCode::BAD_REQUEST); }
    let found = with_db(state, move |conn| {
        let mut result = Vec::new();
        for candidate in candidates {
            for food in foods::foods_by_barcode(conn, &candidate)? {
                if !result.iter().any(|existing: &foods::FoodSummary| existing.id == food.id) {
                    result.push(food);
                }
            }
        }
        Ok(result)
    }).await?;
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
struct NutrientAmount {
    key: String,
    amount_per_100g: f64,
}

#[derive(Serialize)]
struct FoodDetail {
    portions: Vec<Portion>,
    nutrients: Vec<NutrientAmount>,
}

async fn food_detail(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<FoodDetail>, StatusCode> {
    let detail = with_db(state, move |conn| {
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM foods WHERE id = ?1 AND deleted_at IS NULL)", [&id], |row| row.get(0))?;
        if !exists { return Ok(None); }
        let portions = foods::portions(conn, &id)?.into_iter().map(|p| Portion {
            id: p.id, name: p.name, grams: p.grams, is_label_serving: p.is_label_serving,
        }).collect();
        let nutrients = foods::nutrients(conn, &id)?.into_iter().map(|(key, amount_per_100g)| NutrientAmount {
            key, amount_per_100g,
        }).collect();
        Ok(Some(FoodDetail { portions, nutrients }))
    }).await?;
    detail.map(Json).ok_or(StatusCode::NOT_FOUND)
}

fn app(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/foods/search", get(search))
        .route("/api/v1/foods/barcode/{code}", get(barcode))
        .route("/api/v1/foods/{id}", get(food_detail))
        .with_state(state)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database = std::env::var_os("TRACKER_DATABASE").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/tracker.sqlite"));
    let address: SocketAddr = std::env::var("TRACKER_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:3000".into()).parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app(AppState { database: Arc::new(database) })).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::{Body, to_bytes}, http::Request};
    use tower::ServiceExt;
    use tracker_core::food::FoodSource;

    #[tokio::test]
    async fn search_barcode_and_detail() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        let id = foods::insert_food(&conn, &foods::NewFood {
            source: FoodSource::Cnf,
            source_id: Some("banana".into()),
            name: "Banana, raw".into(), brand: None, aliases: None,
            nutrients: vec![("energy", 89.0)],
            portions: vec![foods::NewPortion { name: "1 medium".into(), grams: 118.0, is_label_serving: false }],
            barcodes: vec!["00064100144521".into()],
        }).unwrap().unwrap();
        drop(conn);
        let router = app(AppState { database: Arc::new(database) });
        for (uri, expected) in [
            ("/api/v1/foods/search?q=banana", "Banana, raw"),
            ("/api/v1/foods/barcode/064100144521", "Banana, raw"),
            (&format!("/api/v1/foods/{id}"), "1 medium"),
        ] {
            let response = router.clone().oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 1_000_000).await.unwrap();
            assert!(String::from_utf8_lossy(&body).contains(expected));
        }
        let response = router.oneshot(Request::builder().uri("/api/v1/foods/missing").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
