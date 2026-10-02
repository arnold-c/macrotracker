//! Ordinary authenticated users may deliver independent Library copies.
use crate::{AppState, request_context::OwnerState as State, with_db};
use axum::{
    Json, Router,
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use tracker_db::sharing;

#[derive(Deserialize)]
struct Share {
    food_ids: Vec<String>,
    recipient_ids: Vec<String>,
    #[serde(default)]
    include_photos: bool,
}

async fn recipients(
    State(state): State<AppState>,
) -> Result<Json<Vec<sharing::Recipient>>, StatusCode> {
    let sender = state.user_id.clone();
    with_db(state, move |conn| {
        sharing::recipients(conn, &sender).map(Json)
    })
    .await
}

async fn share(
    State(state): State<AppState>,
    Json(request): Json<Share>,
) -> Result<Json<Vec<sharing::Delivery>>, StatusCode> {
    let sender = state.user_id.clone();
    with_db(state, move |conn| {
        sharing::share(
            conn,
            &sender,
            &request.food_ids,
            &request.recipient_ids,
            request.include_photos,
        )
        .map(Json)
    })
    .await
}

pub fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/sharing/recipients", get(recipients))
        .route("/api/v1/sharing", post(share))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    use tracker_db::{foods, rusqlite::params};

    #[test]
    fn recipient_backup_restores_a_self_contained_graph_without_sender_or_share_bookkeeping() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('alice'),('bob');
            INSERT INTO auth_accounts(user_id,username,password_hash) VALUES ('alice','Alice','unused'),('bob','Bob','unused');
            INSERT INTO foods(id,user_id,source,name) VALUES ('stock','alice','custom','Stock'),('soup','alice','recipe','Soup'),('carrot',NULL,'cnf','Carrot');
            INSERT INTO food_nutrients VALUES ('stock','energy',123),('soup','energy',87),('carrot','energy',51);
            INSERT INTO portions(id,food_id,name,grams) VALUES ('stock-cup','stock','1 cup',100),('soup-serving','soup','1 serving',100);
            INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('recipe','alice','soup',200,2);
            INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES ('stock-ingredient','recipe','stock',100,0),('carrot-ingredient','recipe','carrot',100,1);").unwrap();
        let delivered =
            sharing::share(&mut conn, "alice", &["soup".into()], &["bob".into()], false).unwrap();
        let soup = delivered[0]
            .copied
            .iter()
            .find(|food| food.name == "Soup")
            .unwrap();
        let backup = crate::import::backup(&conn, "bob").unwrap();
        assert!(backup["tables"].get("shared_food_copies").is_none());
        assert!(
            !backup["tables"]["foods"]
                .as_array()
                .unwrap()
                .iter()
                .any(|food| food["user_id"] == "alice")
        );
        let mut restored = tracker_db::open_in_memory().unwrap();
        assert_eq!(
            crate::restore::restore_fresh(&mut restored, &backup).unwrap(),
            "bob"
        );
        let recipe = tracker_db::recipes::get(&restored, "bob", &soup.id)
            .unwrap()
            .unwrap();
        assert_eq!(recipe.ingredients.len(), 2);
        assert_eq!(recipe.ingredients[1].food_id, "carrot");
        assert_ne!(recipe.ingredients[0].food_id, "stock");
        assert!(
            tracker_db::foods::available_to(&restored, "bob", &recipe.ingredients[0].food_id)
                .unwrap()
        );
        assert!(
            restored
                .prepare("PRAGMA foreign_key_check")
                .unwrap()
                .query([])
                .unwrap()
                .next()
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn sender_comes_from_request_context_and_directory_contains_only_public_account_identity()
    {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        for user in ["alice", "bob", "disabled"] {
            conn.execute("INSERT INTO users(id) VALUES (?1)", [user])
                .unwrap();
            conn.execute("INSERT INTO auth_accounts(user_id,username,password_hash,disabled) VALUES (?1,?1,'secret hash',?2)",params![user,user=="disabled"]).unwrap();
        }
        let id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: tracker_core::food::FoodSource::Custom,
                source_id: None,
                name: "Stock".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 123.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        conn.execute("UPDATE foods SET user_id='alice' WHERE id=?1", [&id])
            .unwrap();
        let state = AppState {
            database: database.into(),
            user_id: "bob".into(),
        };
        let mut owner = state.clone();
        owner.user_id = "alice".into();
        let app = crate::request_context::fixture_router(route(), state);
        let mut request = Request::builder()
            .uri("/api/v1/sharing/recipients")
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(owner.clone());
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(body, serde_json::json!([{ "id":"bob", "username":"bob" }]));
        let mut request = Request::builder()
            .method("POST")
            .uri("/api/v1/sharing")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::json!({"food_ids":[id],"recipient_ids":["bob"]}).to_string(),
            ))
            .unwrap();
        request.extensions_mut().insert(owner);
        assert_eq!(
            app.clone().oneshot(request).await.unwrap().status(),
            StatusCode::OK
        );
        // Explicit fixture owner Bob cannot share Alice's food with a spoofed user_id.
        let request = Request::builder()
            .method("POST")
            .uri("/api/v1/sharing")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::json!({"food_ids":[id],"recipient_ids":["alice"],"user_id":"alice"})
                    .to_string(),
            ))
            .unwrap();
        assert_eq!(
            app.oneshot(request).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }
}
