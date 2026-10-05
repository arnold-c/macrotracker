use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[test]
fn hidden_search_preferences_bundle_dependencies_and_reset_only_the_owner() {
    let conn = tracker_db::open_in_memory().unwrap();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('test'), ('other');
         INSERT INTO foods(id,source,name) VALUES ('reference','cnf','Banana');
         INSERT INTO hidden_search_foods(user_id,food_id)
         VALUES ('test','reference'),('other','reference');",
    )
    .unwrap();
    let exported = backup(&conn, "test").unwrap();
    assert_eq!(exported["tables"]["foods"].as_array().unwrap().len(), 1);
    assert_eq!(
        exported["tables"]["hidden_search_foods"],
        serde_json::json!([{"user_id":"test", "food_id":"reference"}])
    );
    for sql in RESET_SQL {
        conn.execute(sql, ["test"]).unwrap();
    }
    assert!(
        tracker_db::foods::hidden_search_ids(&conn, "test")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        tracker_db::foods::hidden_search_ids(&conn, "other").unwrap(),
        vec!["reference"]
    );
}

#[tokio::test]
async fn csv_backup_contains_user_rows_and_empty_table_headers() {
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('test'), ('other');
        INSERT INTO foods(id,user_id,source,name) VALUES ('reference',NULL,'cnf','Banana'),
        ('mine','test','custom','Food, with comma'), ('other-food','other','custom','Other');",
    )
    .unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: database.into(),
        user_id: "test".into(),
    });
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/v1/data/export/csv")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "application/zip");
    let bytes = to_bytes(response.into_body(), 10_000_000).await.unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut foods = String::new();
    archive
        .by_name("foods.csv")
        .unwrap()
        .read_to_string(&mut foods)
        .unwrap();
    let mut reader = csv::Reader::from_reader(foods.as_bytes());
    assert!(
        reader
            .headers()
            .unwrap()
            .iter()
            .any(|column| column == "user_id")
    );
    let rows: Vec<_> = reader.records().map(Result::unwrap).collect();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].iter().any(|value| value == "Food, with comma"));
    let mut weights = String::new();
    archive
        .by_name("weigh_ins.csv")
        .unwrap()
        .read_to_string(&mut weights)
        .unwrap();
    assert!(weights.starts_with("id,user_id,measured_at,"));
}

#[tokio::test]
async fn backup_then_reset_keeps_reference_foods_and_other_users() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('test'), ('other');
        INSERT INTO foods(id,user_id,source,name) VALUES ('reference',NULL,'cnf','Banana'),
          ('mine','test','custom','My food'), ('theirs','other','custom','Their food');
        INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
          VALUES ('entry','test','reference',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');",
    )
    .unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: database.clone().into(),
        user_id: "test".into(),
    });
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/data/export")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let exported: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap();
    let foods = exported["tables"]["foods"].as_array().unwrap();
    assert_eq!(foods.len(), 2);
    assert!(
        foods
            .iter()
            .any(|food| food["id"] == "reference" && food["user_id"].is_null())
    );
    assert!(!foods.iter().any(|food| food["id"] == "theirs"));
    assert_eq!(
        exported["tables"]["log_entries"].as_array().unwrap().len(),
        1
    );
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/data/reset")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"confirmation":"NO"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/data/reset")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"confirmation":"RESET"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let conn = tracker_db::open_existing(&database).unwrap();
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM foods", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM log_entries", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}
