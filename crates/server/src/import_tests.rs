use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[tokio::test]
async fn preview_does_not_write_and_confirm_imports_edited_rows_once() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: database.clone().into(),
        user_id: "test".into(),
    });
    let csv = include_str!("../../import/tests/fixtures/macrofactor/food_log.csv");
    let boundary = "test-boundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"food_log\"; filename=\"export.csv\"\r\nContent-Type: text/csv\r\n\r\n{csv}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"zone\"\r\n\r\nAmerica/Toronto\r\n--{boundary}--\r\n"
    );
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/import/macrofactor/preview")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut preview: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(preview["rows"].as_array().unwrap().len(), 2);
    let conn = tracker_db::open_existing(&database).unwrap();
    assert_eq!(
        tracker_db::diary::entries_for_day(&conn, "test", "2026-01-01")
            .unwrap()
            .len(),
        0
    );
    drop(conn);
    preview["rows"][0]["name"] = "Edited meal".into();
    for expected in [2, 0] {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/import/macrofactor/confirm")
                    .header("content-type", "application/json")
                    .body(Body::from(preview.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let result: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(result["entries"], expected);
    }
    let conn = tracker_db::open_existing(&database).unwrap();
    let entries = tracker_db::diary::entries_for_day(&conn, "test", "2026-01-01").unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].food_name, "Edited meal");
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
