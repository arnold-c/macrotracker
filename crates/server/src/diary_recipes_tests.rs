use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn request(app: &axum::Router, method: &str, payload: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri("/api/v1/diary/entry/recipe")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 100_000).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn recipe_edit_routes_validate_scope_and_persist_an_entry_only_variant() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
        INSERT INTO foods(id,user_id,source,name) VALUES ('food','user','custom','Food'),('recipe','user','recipe','Recipe');
        INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('food','energy',100),('recipe','energy',100);
        INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('r','user','recipe',100,1);
        INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES ('i','r','food',100,0);
        INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','user','recipe',25,25,'2026-01-01T12:00:00Z','2026-01-01','UTC');
        INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',25);").unwrap();
    drop(conn);
    let app = crate::request_context::fixture_app(crate::Owner {
        database: database.clone().into(),
        user_id: "user".into(),
    });
    let (status, detail) = request(&app, "GET", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["recipe"]["ingredients"][0]["grams"], 25.0);
    assert_eq!(
        request(&app, "PUT", json!({"ingredients":[]})).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request(&app, "PUT", json!({"ingredients":[{"index":0,"grams":50}]}))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let (_, detail) = request(&app, "GET", Value::Null).await;
    assert_eq!(detail["modified"], true);
    assert_eq!(detail["original_food_id"], "recipe");
    assert_eq!(detail["recipe"]["ingredients"][0]["grams"], 50.0);
    let other = crate::request_context::fixture_app(crate::Owner {
        database: database.clone().into(),
        user_id: "other".into(),
    });
    assert_eq!(
        request(&other, "GET", Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &other,
            "PUT",
            json!({"ingredients":[{"index":0,"grams":1}]})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let conn = tracker_db::open_existing(&database).unwrap();
    assert_eq!(
        tracker_db::recipes::get(&conn, "user", "recipe")
            .unwrap()
            .unwrap()
            .ingredients[0]
            .grams,
        100.0
    );
    assert_eq!(
        tracker_db::diary_recipes::get(&conn, "user", "entry")
            .unwrap()
            .unwrap()
            .recipe
            .ingredients[0]
            .grams,
        50.0
    );
    assert_eq!(
        tracker_db::diary::entries_for_day(&conn, "user", "2026-01-01").unwrap()[0].recipe_modified,
        true
    );
}
