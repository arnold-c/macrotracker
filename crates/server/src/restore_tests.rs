use super::*;
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[tokio::test]
async fn backup_reset_restore_preserves_user_data_and_reference_catalogue() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute_batch("INSERT INTO users(id) VALUES ('test'), ('other');
        INSERT INTO foods(id,user_id,source,name) VALUES
          ('reference',NULL,'cnf','Banana'), ('mine','test','custom','My food'),
          ('theirs','other','custom','Their food');
        INSERT INTO portions(id,food_id,name,grams) VALUES ('serving','mine','1 serving',100);
        INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('mine','energy',150);
        INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
          VALUES ('entry','test','mine','serving',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
        INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',150);
        INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
          VALUES ('weight','test','2026-01-01T12:00:00Z','2026-01-01','UTC',80);
        INSERT INTO profiles(user_id,formula_sex,birth_date,height_cm,activity_factor)
          VALUES ('test','male','1990-01-01',180,1.2);").unwrap();
    let original = crate::import::backup(&conn, "test").unwrap();
    drop(conn);
    let router = crate::app(crate::AppState { database: database.clone().into(), user_id: "test".into() });
    let reset = router.clone().oneshot(Request::builder().method("POST").uri("/api/v1/data/reset")
        .header("content-type", "application/json").body(Body::from(r#"{"confirmation":"RESET"}"#)).unwrap()).await.unwrap();
    assert_eq!(reset.status(), StatusCode::NO_CONTENT);
    let request = serde_json::json!({"confirmation": "RESTORE", "backup": original});
    let restored = router.clone().oneshot(Request::builder().method("POST").uri("/api/v1/data/restore")
        .header("content-type", "application/json").body(Body::from(request.to_string())).unwrap()).await.unwrap();
    assert_eq!(restored.status(), StatusCode::OK);
    let result: Value = serde_json::from_slice(&to_bytes(restored.into_body(), 10_000).await.unwrap()).unwrap();
    assert!(result["rows"].as_u64().unwrap() >= 6);
    let conn = tracker_db::open_existing(&database).unwrap();
    let mut restored_backup = crate::import::backup(&conn, "test").unwrap();
    let mut expected = original.clone();
    // seq is an internal FTS rowid, not a portable food identifier.
    restored_backup["tables"]["foods"][0].as_object_mut().unwrap().remove("seq");
    expected["tables"]["foods"][0].as_object_mut().unwrap().remove("seq");
    assert_eq!(restored_backup, expected);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM foods WHERE id IN ('reference','theirs')", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
    drop(conn);
    let duplicate = router.oneshot(Request::builder().method("POST").uri("/api/v1/data/restore")
        .header("content-type", "application/json").body(Body::from(request.to_string())).unwrap()).await.unwrap();
    assert_eq!(duplicate.status(), StatusCode::BAD_REQUEST);
}

#[test]
fn restores_backups_larger_than_one_hundred_thousand_rows() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute_batch("INSERT INTO users(id) VALUES ('test');
        INSERT INTO foods(id,user_id,source,name) VALUES ('food','test','custom','Food');").unwrap();
    let nutrients: i64 = conn.query_row("SELECT COUNT(*) FROM nutrients", [], |r| r.get(0)).unwrap();
    let entries = 100_000 / nutrients + 100;
    for i in 0..entries {
        conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES (?1,'test','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC')", [format!("e{i}")]).unwrap();
    }
    conn.execute("INSERT INTO log_nutrients SELECT e.id, n.key, 1 FROM log_entries e, nutrients n", []).unwrap();
    let backup = crate::import::backup(&conn, "test").unwrap();
    conn.execute_batch("DELETE FROM log_entries; DELETE FROM foods;").unwrap();
    let rows = restore(&mut conn, "test", &backup).unwrap();
    assert!(rows > 100_000);
}

#[test]
fn late_foreign_key_failure_rolls_back_every_insert() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test')", []).unwrap();
    let before = crate::import::backup(&conn, "test").unwrap();
    let mut invalid = before.clone();
    invalid["tables"]["foods"] = serde_json::json!([{
        "seq": 10, "id": "new-food", "user_id": "test", "source": "custom",
        "source_id": null, "name": "Food", "brand": null, "aliases": null,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        "deleted_at": null, "catalogue": null
    }]);
    invalid["tables"]["log_entries"] = serde_json::json!([{
        "id": "entry", "user_id": "test", "food_id": "missing-reference",
        "portion_id": null, "quantity": 1, "grams": 100,
        "eaten_at": "2026-01-01T12:00:00Z", "local_date": "2026-01-01",
        "time_zone": "UTC", "updated_at": "2026-01-01T12:00:00Z",
        "deleted_at": null, "import_key": null
    }]);
    assert!(restore(&mut conn, "test", &invalid).is_err());
    assert_eq!(crate::import::backup(&conn, "test").unwrap(), before);
}

#[test]
fn malformed_or_cross_user_backup_cannot_partially_restore() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test')", []).unwrap();
    let original = crate::import::backup(&conn, "test").unwrap();
    let mut invalid = original.clone();
    invalid["tables"]["weigh_ins"] = serde_json::json!([{"id": "bad"}]);
    assert!(restore(&mut conn, "test", &invalid).is_err());
    invalid = original.clone();
    invalid["user_id"] = "other".into();
    assert!(restore(&mut conn, "test", &invalid).is_err());
    assert_eq!(crate::import::backup(&conn, "test").unwrap(), original);
}
