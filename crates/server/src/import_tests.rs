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
