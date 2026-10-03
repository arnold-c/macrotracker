//! Owned custom-food transport and immutable diary history opt-in.
use crate::food_api::Food;
use crate::request_context::{CreatedEntry, no_content_or_not_found};
use crate::{AppState, Owner};
use axum::{Json, Router, extract::Path, http::StatusCode, routing::get};
use serde::Deserialize;
use tracker_db::foods;

#[derive(Deserialize)]
struct CustomPortion {
    name: String,
    grams: f64,
    is_label_serving: bool,
}

#[derive(Deserialize)]
struct CustomFoodPayload {
    name: String,
    brand: Option<String>,
    nutrients: std::collections::BTreeMap<String, f64>,
    portions: Vec<CustomPortion>,
    barcodes: Vec<String>,
    staging_id: Option<String>,
    portion_reference: Option<tracker_db::custom_foods::PortionReference>,
}

async fn list_custom_foods(state: Owner) -> Result<Json<Vec<Food>>, StatusCode> {
    let foods = state
        .db(move |conn, user_id| tracker_db::custom_foods::list(conn, user_id))
        .await?;
    Ok(Json(foods.into_iter().map(Food::from).collect()))
}

#[derive(Deserialize)]
struct EditCustomFood {
    #[serde(flatten)]
    food: CustomFoodPayload,
    revise_history: bool,
}

async fn edit_custom_food(
    state: Owner,
    Path(id): Path<String>,
    Json(payload): Json<EditCustomFood>,
) -> Result<StatusCode, StatusCode> {
    let found = state
        .db(move |conn, user_id| {
            let food = payload.food;
            let nutrients: Vec<_> = food
                .nutrients
                .iter()
                .map(|(k, v)| (k.as_str(), *v))
                .collect();
            let portions: Vec<_> = food
                .portions
                .iter()
                .map(|p| foods::NewPortion {
                    name: p.name.clone(),
                    grams: p.grams,
                    is_label_serving: p.is_label_serving,
                })
                .collect();
            let barcodes: Vec<_> = food.barcodes.iter().map(String::as_str).collect();
            tracker_db::custom_foods::update(
                conn,
                user_id,
                &id,
                &tracker_db::custom_foods::CustomFood {
                    name: &food.name,
                    brand: food.brand.as_deref(),
                    nutrients: &nutrients,
                    portions: &portions,
                    barcodes: &barcodes,
                },
                payload.revise_history,
            )
        })
        .await?;
    no_content_or_not_found(found)
}

async fn create_custom_food(
    state: Owner,
    Json(food): Json<CustomFoodPayload>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    let id = state
        .db(move |conn, user_id| {
            let nutrients: Vec<_> = food
                .nutrients
                .iter()
                .map(|(key, value)| (key.as_str(), *value))
                .collect();
            let portions: Vec<_> = food
                .portions
                .iter()
                .map(|p| foods::NewPortion {
                    name: p.name.clone(),
                    grams: p.grams,
                    is_label_serving: p.is_label_serving,
                })
                .collect();
            let barcodes: Vec<_> = food.barcodes.iter().map(String::as_str).collect();
            tracker_db::custom_foods::create(
                conn,
                &tracker_db::custom_foods::CreateCustomFood {
                    staging_id: food.staging_id.as_deref(),
                    reference: food.portion_reference.as_ref(),
                    ..tracker_db::custom_foods::CreateCustomFood::new(
                        user_id,
                        &tracker_db::custom_foods::CustomFood {
                            name: &food.name,
                            brand: food.brand.as_deref(),
                            nutrients: &nutrients,
                            portions: &portions,
                            barcodes: &barcodes,
                        },
                    )
                },
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/custom-foods",
            get(list_custom_foods).post(create_custom_food),
        )
        .route(
            "/api/v1/custom-foods/{id}",
            axum::routing::put(edit_custom_food),
        )
}
#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use std::sync::Arc;
    use tower::ServiceExt;
    use tracker_core::food::FoodSource;
    use tracker_db::foods;
    #[tokio::test]
    async fn custom_food_can_be_found_by_barcode() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::OpenFoodFacts,
                source_id: Some("027000612323".into()),
                name: "Incorrect bar".into(),
                brand: None,
                aliases: None,
                nutrients: vec![],
                portions: vec![],
                barcodes: vec!["00027000612323".into()],
            },
        )
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({"name":"Protein bar", "brand":"Example",
            "nutrients":{"energy":200,"protein":20},
            "portions":[{"name":"1 bar","grams":40,"is_label_serving":true}],
            "barcodes":["027000612323"]});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/custom-foods")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/foods/barcode/027000612323")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let found: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(found[0]["name"], "Protein bar");
        assert_eq!(found[1]["name"], "Incorrect bar");
    }
}
