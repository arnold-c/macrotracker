//! Multi-feature application contracts, using the actual route composition.
use axum::http::StatusCode;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use std::sync::Arc;
use tower::ServiceExt;
use tracker_core::food::FoodSource;
use tracker_db::foods;

#[tokio::test]
async fn personal_read_responses_keep_exact_json_shapes() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute_batch(
            "INSERT INTO users(id) VALUES ('test');
             INSERT INTO profiles(user_id,formula_sex,birth_date,height_cm,activity_factor)
             VALUES ('test','female','1990-01-01',165,1.3);
             INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
             VALUES ('weight','test','2026-01-01T12:00:00Z','2026-01-01','UTC',80.2);
             INSERT INTO foods(id,source,name) VALUES ('food','cnf','Food');
             INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
             VALUES ('entry','test','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
             INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',100);",
        ).unwrap();
    let router = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(database),
        user_id: "test".into(),
    });
    for (path, expected) in [
        (
            "/api/v1/profile",
            r#"{"formula_sex":"female","birth_date":"1990-01-01","height_cm":165.0,"activity_factor":1.3}"#,
        ),
        (
            "/api/v1/weigh-ins",
            r#"[{"id":"weight","measured_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","kg":80.2}]"#,
        ),
        (
            "/api/v1/diary?date=2026-01-01",
            r#"[{"id":"entry","food_id":"food","food_name":"Food","is_recipe":false,"recipe_modified":false,"can_share":false,"brand":null,"portion_id":"100g","portion_name":"100 g","quantity":1.0,"grams":100.0,"eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC","nutrients":[{"key":"energy","amount":100.0}]}]"#,
        ),
    ] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(body.as_ref(), expected.as_bytes(), "{path}");
    }
}

#[tokio::test]
async fn researched_copy_preserves_nutrition_evidence_and_later_edits() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(database.clone()),
        user_id: "test".into(),
    });
    let reference = serde_json::json!({"quantity":2.0,"label":"tsp","grams":5.6,
            "url":"https://example.com/source","quote":"1 tsp weighs 2.8 g","note":"Metric level teaspoon estimate."});
    let mut payload = serde_json::json!({"name":"Garlic powder copy","brand":null,"barcodes":[],
            "nutrients":{"energy":331,"protein":16.6},"portions":[{"name":"2 tsp","grams":5.6,"is_label_serving":true}],
            "portion_reference":reference});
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
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let id = created["id"].as_str().unwrap();
    payload.as_object_mut().unwrap().remove("portion_reference");
    payload["revise_history"] = serde_json::json!(false);
    payload["portions"][0]["grams"] = serde_json::json!(6.0);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/custom-foods/{id}"))
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response = router
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/foods/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let food: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(food["portion_reference"], reference);
    assert_eq!(food["portions"][0]["grams"], 6.0);
    assert!(
        food["nutrients"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["key"] == "energy" && n["amount_per_100g"] == 331.0)
    );
    let conn = tracker_db::open(&database).unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM foods", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[cfg(feature = "web")]
#[tokio::test]
async fn serves_embedded_web_and_rejects_unknown_api_paths() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    tracker_db::open(&database).unwrap();
    let router = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(database),
        user_id: "test-user".into(),
    });
    for path in ["/", "/foods", "/settings", "/settings/accounts"] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
    }
    let wasm = crate::web_assets::scanner_wasm_path().expect("scanner WASM in web build");
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{wasm}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "application/wasm");
    assert!(
        response.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    for (path, mime) in [
        ("/manifest.webmanifest", "application/manifest+json"),
        ("/icons/icon-192.png", "image/png"),
        ("/icons/icon-512.png", "image/png"),
        ("/service-worker.js", "text/javascript"),
    ] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["content-type"], mime, "{path}");
        assert_eq!(response.headers()["cache-control"], "no-cache", "{path}");
    }
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/v1/missing")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn weight_chart_summary_and_expenditure_share_latent_weight() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let mut conn = tracker_db::open(&database).unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
        .unwrap();
    tracker_db::goals::start_program(
        &mut conn,
        &tracker_db::goals::ProgramInput {
            start: tracker_db::goals::ProgramStart::Confirmed {
                started_on: "2026-01-01",
                prior: tracker_core::expenditure::Prior::new(2000.0, 400.0).unwrap(),
                target_weight_kg: None,
            },
            ..tracker_db::goals::ProgramInput::configuration("test-user", Some(0.0), None, 1.5, 0.8)
        },
    )
    .unwrap();
    for (date, kg) in [("2026-01-01", 80.0), ("2026-01-03", 81.0)] {
        let instant = format!("{date}T12:00:00Z");
        tracker_db::weigh_ins::add(
            &conn,
            &tracker_db::weigh_ins::NewWeighIn {
                user_id: "test-user",
                measured_at: &instant,
                local_date: date,
                time_zone: "UTC",
                kg,
            },
        )
        .unwrap();
    }
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(database),
        user_id: "test-user".into(),
    });
    let fetch = |path: &'static str| {
        let router = router.clone();
        async move {
            let response = router
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            serde_json::from_slice::<serde_json::Value>(
                &to_bytes(response.into_body(), 20000).await.unwrap(),
            )
            .unwrap()
        }
    };
    let weights = fetch("/api/v1/weight-trend?date=2026-01-03&today=2026-01-04").await;
    let expenditure = fetch("/api/v1/expenditure?date=2026-01-03&today=2026-01-04").await;
    let summary = fetch("/api/v1/summary/today?date=2026-01-03&today=2026-01-04").await;
    assert_eq!(weights[2]["kg"], expenditure[2]["trend_kg"]);
    assert_eq!(summary["trend_kg"], weights[2]["kg"]);
    assert!(weights[1]["kg"].as_f64().unwrap() > 0.0);
    assert!(
        expenditure[2]["lower50"].as_f64().unwrap() > expenditure[2]["lower80"].as_f64().unwrap()
    );
}

#[tokio::test]
async fn food_without_named_portions_can_be_logged_by_grams() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
        .unwrap();
    let id = foods::insert_food(
        &conn,
        &foods::NewFood {
            source: FoodSource::Cnf,
            source_id: Some("plain".into()),
            name: "Plain food".into(),
            brand: None,
            aliases: None,
            nutrients: vec![("energy", 100.0)],
            portions: vec![],
            barcodes: vec![],
        },
    )
    .unwrap()
    .unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(database),
        user_id: "test-user".into(),
    });
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/foods/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let detail: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(detail["default_portion_id"], "1g");
    assert_eq!(detail["default_quantity"], 100.0);
    assert_eq!(detail["portions"][0]["name"], "1 g");
    assert_eq!(detail["portions"][1]["name"], "1 oz");
    assert_eq!(detail["portions"][2]["name"], "100 g");
    let entry = serde_json::json!({"food_id":id,"portion_id":"100g","quantity":1.25,
            "eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/diary")
                .header("content-type", "application/json")
                .body(Body::from(entry.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/v1/diary?date=2026-01-01")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let entries: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(entries[0]["grams"], 125.0);
    assert_eq!(entries[0]["food_name"], "Plain food");
    assert_eq!(entries[0]["portion_name"], "100 g");
    assert_eq!(entries[0]["quantity"], 1.25);
    assert_eq!(entries[0]["nutrients"][0]["amount"], 125.0);
    let direct = serde_json::json!({"food_id":id,"portion_id":"1g","quantity":37.0,
            "eaten_at":"2026-01-01T14:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
    let response = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(dir.path().join("tracker.sqlite")),
        user_id: "test-user".into(),
    })
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/api/v1/diary")
            .header("content-type", "application/json")
            .body(Body::from(direct.to_string()))
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
    let entries = tracker_db::diary::entries_for_day(&conn, "test-user", "2026-01-01").unwrap();
    assert_eq!(entries[1].grams, 37.0);
    assert_eq!(entries[1].nutrients[0].amount, 37.0);
    drop(conn);
    let ounces = serde_json::json!({"food_id":id,"portion_id":"1oz","quantity":2.0,
            "eaten_at":"2026-01-01T16:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
    let response = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(dir.path().join("tracker.sqlite")),
        user_id: "test-user".into(),
    })
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/api/v1/diary")
            .header("content-type", "application/json")
            .body(Body::from(ounces.to_string()))
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
    let entries = tracker_db::diary::entries_for_day(&conn, "test-user", "2026-01-01").unwrap();
    assert_eq!(entries[2].portion_id, "1oz");
    assert!((entries[2].grams - 56.699_046_25).abs() < 1e-9);
    assert!((entries[2].nutrients[0].amount - 56.699_046_25).abs() < 1e-9);
}

#[tokio::test]
async fn recent_foods_carry_the_amount_to_queue() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    let eaten = chrono::Utc::now() - chrono::Duration::days(1);
    conn.execute_batch(&format!(
        "INSERT INTO users(id) VALUES ('test');
         INSERT INTO foods(id,source,name,brand) VALUES ('oats','custom','Oats','Mill');
         INSERT INTO portions(id,food_id,name,grams) VALUES ('cup','oats','1 cup',80);
         INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g)
         VALUES ('oats','energy',380),('oats','protein',13),('oats','fibre',10);
         INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
         VALUES ('entry','test','oats','cup',1.5,120,'{}','{}','UTC');",
        eaten.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        eaten.format("%Y-%m-%d"),
    ))
    .unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(database),
        user_id: "test".into(),
    });
    let get = |uri: String| {
        router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
    };
    let response = get(format!(
        "/api/v1/foods/recent?time={}",
        eaten.format("%H%%3A%M")
    ))
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let recent: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 100_000).await.unwrap()).unwrap();
    assert_eq!(recent.as_array().unwrap().len(), 1);
    let oats = &recent[0];
    assert_eq!(oats["id"], "oats");
    assert_eq!(oats["name"], "Oats");
    assert_eq!(oats["brand"], "Mill");
    assert_eq!(oats["source"], "custom");
    assert_eq!(oats["near_time"], true);
    assert_eq!(oats["default_portion_id"], "cup");
    assert_eq!(oats["default_quantity"], 1.5);
    assert_eq!(oats["portions"][0]["name"], "1 cup");
    // Core macros only, per 100 g; unrecorded ones are absent.
    assert_eq!(
        oats["macros"],
        serde_json::json!([
            {"key": "energy", "amount_per_100g": 380.0},
            {"key": "protein", "amount_per_100g": 13.0}
        ])
    );
    let response = get("/api/v1/foods/recent?time=25%3A00".into())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn food_lookup_and_diary_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
        .unwrap();
    let id = foods::insert_food(
        &conn,
        &foods::NewFood {
            source: FoodSource::Cnf,
            source_id: Some("banana".into()),
            name: "Banana, raw".into(),
            brand: None,
            aliases: None,
            nutrients: vec![("energy", 89.0)],
            portions: vec![foods::NewPortion {
                name: "1 medium".into(),
                grams: 118.0,
                is_label_serving: false,
            }],
            barcodes: vec!["00064100144521".into()],
        },
    )
    .unwrap()
    .unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: Arc::new(database),
        user_id: "test-user".into(),
    });
    for (uri, expected) in [
        ("/api/v1/foods/search?q=banana", "Banana, raw"),
        ("/api/v1/foods/barcode/064100144521", "Banana, raw"),
        (&format!("/api/v1/foods/{id}"), "1 medium"),
    ] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1_000_000).await.unwrap();
        assert!(String::from_utf8_lossy(&body).contains(expected));
    }
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/foods/missing")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let conn = tracker_db::open(&dir.path().join("tracker.sqlite")).unwrap();
    let portion_id = foods::portions(&conn, &id).unwrap().remove(0).id;
    drop(conn);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/foods/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let detail: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(detail["default_portion_id"], portion_id);
    let payload = serde_json::json!({
        "food_id": id, "portion_id": portion_id, "quantity": 1.5,
        "eaten_at": "2026-01-01T04:30:00Z", "local_date": "2025-12-31",
        "time_zone": "America/Toronto"
    });
    let mut invalid = payload.clone();
    invalid["portion_id"] = "missing".into();
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/diary")
                .header("content-type", "application/json")
                .body(Body::from(invalid.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/diary")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    let entry_id = created["id"].as_str().unwrap();
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/diary?date=2025-12-31")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let listed: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(listed[0]["grams"], 177.0);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/foods/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let detail: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(detail["default_portion_id"], portion_id);
    assert_eq!(detail["default_quantity"], 1.5);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/foods/{id}?time=23%3A30"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let detail: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(detail["default_quantity"], 1.5);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/foods/{id}?time=25%3A00"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/foods/usage?ids={id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let usage: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(usage[&id]["portion_name"], "1 medium");
    assert_eq!(usage[&id]["quantity"], 1.5);
    let amount = serde_json::json!({"portion_id": portion_id, "quantity": 2.0});
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/diary/{entry_id}"))
                .header("content-type", "application/json")
                .body(Body::from(amount.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/diary?date=2025-12-31")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let listed: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(listed[0]["grams"], 236.0);
    let response = router
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/diary/{entry_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}
