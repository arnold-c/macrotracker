use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[test]
fn shared_catalogue_matches_are_remapped_but_never_overwritten() {
    let source = tracker_db::open_in_memory().unwrap();
    source.execute_batch("INSERT INTO users(id) VALUES ('test');
        INSERT INTO foods(id,source,source_id,name) VALUES ('old','cnf','42','Old banana');
        INSERT INTO portions(id,food_id,name,grams) VALUES ('old-portion','old','1 banana',118);
        INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('old','energy',89);
        INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','test','old','old-portion',1,118,'2026-01-01T12:00:00Z','2026-01-01','UTC');").unwrap();
    let backup = crate::personal_export::backup(&source, "test").unwrap();
    let mut target = tracker_db::open_in_memory().unwrap();
    target.execute_batch("INSERT INTO users(id) VALUES ('test');
        INSERT INTO foods(id,source,source_id,name) VALUES ('new','cnf','42','Current banana');
        INSERT INTO portions(id,food_id,name,grams) VALUES ('new-portion','new','1 banana',118);
        INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('new','energy',90);").unwrap();
    let report = restore(
        &mut target,
        "test",
        &backup,
        &Resolutions {
            default: Some(Choice::Replace),
            choices: HashMap::new(),
        },
    )
    .unwrap();
    assert!(
        report
            .conflicts
            .iter()
            .all(|conflict| !conflict.replaceable)
    );
    assert_eq!(report.tables["foods"].kept, 1);
    assert_eq!(report.tables["food_nutrients"].kept, 1);
    assert_eq!(
        target
            .query_row("SELECT name FROM foods WHERE id='new'", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "Current banana"
    );
    assert_eq!(
        tracker_db::foods::nutrients(&target, "new").unwrap(),
        vec![("energy".into(), 90.0)]
    );
    let entry = tracker_db::diary::entries_for_day(&target, "test", "2026-01-01")
        .unwrap()
        .remove(0);
    assert_eq!(entry.food_id, "new");
    assert_eq!(entry.portion_id, "new-portion");
    assert_eq!(
        target
            .query_row("SELECT count(*) FROM foods", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn unowned_catalogue_children_cannot_be_smuggled_into_a_restore() {
    let source = tracker_db::open_in_memory().unwrap();
    seeded(&source);
    let mut backup = crate::personal_export::backup(&source, "test").unwrap();
    backup["tables"]["food_nutrients"][0]["food_id"] = "theirs".into();
    let mut target = tracker_db::open_in_memory().unwrap();
    seeded(&target);
    assert!(restore(&mut target, "test", &backup, &keep_all()).is_err());
    assert!(
        tracker_db::foods::nutrients(&target, "theirs")
            .unwrap()
            .is_empty()
    );
}

fn seeded(conn: &Connection) {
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
}

#[test]
fn one_time_recipe_variants_round_trip_without_becoming_library_recipes() {
    let mut source = tracker_db::open_in_memory().unwrap();
    seeded(&source);
    let recipe = tracker_db::recipes::create(
        &mut source,
        &tracker_db::recipes::RecipeInput::new(
            "test",
            "Recipe",
            100.0,
            1.0,
            &[tracker_db::recipes::RecipeIngredient {
                food_id: "mine",
                portion_id: "1g",
                quantity: 100.0,
                source: None,
            }],
        ),
    )
    .unwrap();
    tracker_db::diary::replace_food(&mut source, "test", "entry", &recipe, "1g", 50.0).unwrap();
    tracker_db::diary_recipes::save(
        &mut source,
        "test",
        "entry",
        &[tracker_db::diary_recipes::IngredientChange {
            index: 0,
            grams: 25.0,
        }],
    )
    .unwrap();
    let backup = crate::personal_export::backup(&source, "test").unwrap();
    let mut target = tracker_db::open_in_memory().unwrap();
    target
        .execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    restore(&mut target, "test", &backup, &keep_all()).unwrap();
    let detail = tracker_db::diary_recipes::get(&target, "test", "entry")
        .unwrap()
        .unwrap();
    assert!(detail.modified);
    assert_eq!(detail.original_food_id, recipe);
    assert_eq!(detail.recipe.ingredients[0].grams, 25.0);
    assert_eq!(tracker_db::recipes::list(&target, "test").unwrap().len(), 1);
    let mut legacy = backup;
    for row in legacy["tables"]["recipes"].as_array_mut().unwrap() {
        row.as_object_mut()
            .unwrap()
            .remove("original_recipe_food_id");
    }
    let mut old_target = tracker_db::open_in_memory().unwrap();
    old_target
        .execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    restore(&mut old_target, "test", &legacy, &keep_all()).unwrap();
}

#[test]
fn serving_evidence_round_trips_and_old_backups_restore_without_it() {
    let source = tracker_db::open_in_memory().unwrap();
    seeded(&source);
    let reference = serde_json::json!({"quantity":1,"label":"tsp","grams":2.8,
        "url":"https://example.com/source","quote":"1 tsp weighs 2.8 g","note":"Level metric teaspoon."}).to_string();
    source
        .execute(
            "UPDATE foods SET portion_reference=?1 WHERE id='mine'",
            [&reference],
        )
        .unwrap();
    let backup = crate::personal_export::backup(&source, "test").unwrap();
    let mut target = tracker_db::open_in_memory().unwrap();
    target
        .execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    restore(&mut target, "test", &backup, &keep_all()).unwrap();
    assert_eq!(
        target
            .query_row(
                "SELECT portion_reference FROM foods WHERE id='mine'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        reference
    );
    let mut legacy = backup;
    for food in legacy["tables"]["foods"].as_array_mut().unwrap() {
        food.as_object_mut().unwrap().remove("portion_reference");
    }
    let mut target = tracker_db::open_in_memory().unwrap();
    target
        .execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    restore(&mut target, "test", &legacy, &keep_all()).unwrap();
    assert_eq!(
        target
            .query_row(
                "SELECT portion_reference FROM foods WHERE id='mine'",
                [],
                |r| r.get::<_, Option<String>>(0)
            )
            .unwrap(),
        None
    );
}

#[test]
fn check_in_decisions_round_trip_and_older_backups_restore_without_them() {
    let source = tracker_db::open_in_memory().unwrap();
    seeded(&source);
    source.execute_batch("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd)
          VALUES ('goal','test',0,1.5,0.8,'2026-01-01',2400,480);
        INSERT INTO targets(id,user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g,
          decision,decided_on,suggested_calories,suggested_protein_g,suggested_fat_g,suggested_carbohydrate_g,
          previous_calories,previous_protein_g,previous_fat_g,previous_carbohydrate_g)
          VALUES ('target','test','goal','2026-01-05',2000,120,64,236,28,
          'rejected','2026-01-07',2500,120,64,361,2000,120,64,236);").unwrap();
    let backup = crate::personal_export::backup(&source, "test").unwrap();
    let restored = |backup: &Value| {
        let mut target = tracker_db::open_in_memory().unwrap();
        target
            .execute("INSERT INTO users(id) VALUES ('test')", [])
            .unwrap();
        restore(&mut target, "test", backup, &keep_all()).unwrap();
        tracker_db::goals::decisions(&target, "test").unwrap()
    };
    assert_eq!(
        restored(&backup),
        tracker_db::goals::decisions(&source, "test").unwrap()
    );
    let mut legacy = backup;
    for target in legacy["tables"]["targets"].as_array_mut().unwrap() {
        let target = target.as_object_mut().unwrap();
        target.retain(|column, _| {
            !column.starts_with("decision")
                && !column.starts_with("decided")
                && !column.starts_with("suggested_")
                && !column.starts_with("previous_")
        });
    }
    assert!(restored(&legacy).is_empty());
}

#[test]
fn colour_schemes_round_trip_and_older_backups_restore_without_them() {
    let source = tracker_db::open_in_memory().unwrap();
    seeded(&source);
    tracker_db::preferences::set_colour_schemes(&source, "test", r#"{"custom":[]}"#).unwrap();
    let backup = crate::personal_export::backup(&source, "test").unwrap();
    let restored = |backup: &Value| {
        let mut target = tracker_db::open_in_memory().unwrap();
        target
            .execute("INSERT INTO users(id) VALUES ('test')", [])
            .unwrap();
        restore(&mut target, "test", backup, &keep_all()).unwrap();
        tracker_db::preferences::colour_schemes(&target, "test").unwrap()
    };
    assert_eq!(restored(&backup).as_deref(), Some(r#"{"custom":[]}"#));
    let mut legacy = backup;
    for row in legacy["tables"]["preferences"].as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("colour_schemes");
    }
    assert_eq!(restored(&legacy), None);
}

#[test]
fn restores_library_queue_and_upgrades_pre_library_backups() {
    let source = tracker_db::open_in_memory().unwrap();
    seeded(&source);
    source.execute("INSERT INTO library_imports(id,user_id,food_id,category,name,payload,state) VALUES ('job','test','mine','custom','My food','{}','running')",[]).unwrap();
    let backup = crate::personal_export::backup(&source, "test").unwrap();
    let mut target = tracker_db::open_in_memory().unwrap();
    target
        .execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    restore(&mut target, "test", &backup, &keep_all()).unwrap();
    assert_eq!(
        target
            .query_row(
                "SELECT state FROM library_imports WHERE id='job'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "pending"
    );
    let mut legacy = backup;
    let tables = legacy["tables"].as_object_mut().unwrap();
    tables.remove("library_imports");
    for food in tables["foods"].as_array_mut().unwrap() {
        food.as_object_mut().unwrap().remove("library_hidden");
    }
    assert_eq!(preview(&mut target, "test", &legacy).unwrap().unresolved, 0);
}

#[test]
fn recipe_provenance_round_trips_and_legacy_backups_default_to_unknown_source() {
    let source = tracker_db::open_in_memory().unwrap();
    seeded(&source);
    let provenance =
        serde_json::json!({"kind":"photo","image":"data:image/png;base64,iVBORw0KGgo="})
            .to_string();
    source.execute("INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings,import_source) VALUES ('recipe','test','mine',100,1,?1)",[&provenance]).unwrap();
    source.execute("INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position,source_text,source_grams) VALUES ('ingredient','recipe','reference',100,0,'1 banana (118 g)',118)",[]).unwrap();
    tracker_db::recipes::set_reference_url(
        &source,
        "test",
        "mine",
        Some("https://example.com/reference"),
    )
    .unwrap();
    let backup = crate::personal_export::backup(&source, "test").unwrap();
    let mut target = tracker_db::open_in_memory().unwrap();
    target
        .execute_batch(
            "INSERT INTO users(id) VALUES ('test');
        INSERT INTO foods(id,source,name) VALUES ('reference','cnf','Banana');",
        )
        .unwrap();
    restore(&mut target, "test", &backup, &keep_all()).unwrap();
    let detail = tracker_db::recipes::get(&target, "test", "mine")
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(detail.import_source).unwrap(),
        serde_json::from_str::<Value>(&provenance).unwrap()
    );
    assert_eq!(
        detail.reference_url.as_deref(),
        Some("https://example.com/reference")
    );
    assert_eq!(
        detail.ingredients[0].source.as_ref().unwrap().text,
        "1 banana (118 g)"
    );
    assert_eq!(
        detail.ingredients[0].source.as_ref().unwrap().grams,
        Some(118.0)
    );
    let mut legacy = backup;
    for row in legacy["tables"]["recipes"].as_array_mut().unwrap() {
        for column in ["import_source", "item_label", "item_count", "reference_url"] {
            row.as_object_mut().unwrap().remove(column);
        }
    }
    for row in legacy["tables"]["recipe_ingredients"]
        .as_array_mut()
        .unwrap()
    {
        for column in ["source_text", "source_grams"] {
            row.as_object_mut().unwrap().remove(column);
        }
    }
    let mut old_target = tracker_db::open_in_memory().unwrap();
    old_target
        .execute_batch(
            "INSERT INTO users(id) VALUES ('test');
        INSERT INTO foods(id,source,name) VALUES ('reference','cnf','Banana');",
        )
        .unwrap();
    restore(&mut old_target, "test", &legacy, &keep_all()).unwrap();
    let detail = tracker_db::recipes::get(&old_target, "test", "mine")
        .unwrap()
        .unwrap();
    assert!(detail.import_source.is_none());
    assert!(detail.reference_url.is_none());
    assert!(detail.ingredients[0].source.is_none());
}

fn keep_all() -> Resolutions {
    Resolutions {
        default: Some(Choice::Keep),
        choices: HashMap::new(),
    }
}

async fn post(router: &Router, uri: &str, body: Value) -> (StatusCode, Value) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 10_000_000).await.unwrap();
    // Errors are plain text; keep them visible in assertion failures.
    (
        status,
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into())),
    )
}

#[tokio::test]
async fn backup_reset_restore_preserves_user_data_and_reference_catalogue() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    seeded(&conn);
    let original = crate::personal_export::backup(&conn, "test").unwrap();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: database.clone().into(),
        user_id: "test".into(),
    });
    let (status, _) = post(
        &router,
        "/api/v1/data/reset",
        serde_json::json!({"confirmation": "RESET"}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let request = serde_json::json!({"confirmation": "RESTORE", "backup": original});
    let (status, result) = post(&router, "/api/v1/data/restore", request.clone()).await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert!(result["rows"].as_u64().unwrap() >= 6);
    let conn = tracker_db::open_existing(&database).unwrap();
    let mut restored_backup = crate::personal_export::backup(&conn, "test").unwrap();
    let mut expected = original.clone();
    // seq is an internal FTS rowid, not a portable food identifier.
    restored_backup["tables"]["foods"][0]
        .as_object_mut()
        .unwrap()
        .remove("seq");
    expected["tables"]["foods"][0]
        .as_object_mut()
        .unwrap()
        .remove("seq");
    assert_eq!(restored_backup, expected);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM foods WHERE id IN ('reference','theirs')",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        2
    );
    drop(conn);
    // Restoring the same backup again is a no-op, not an error.
    let (status, result) = post(&router, "/api/v1/data/restore", request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["rows"], 0);
    assert_eq!(result["report"]["conflict_total"], 0);
    assert_eq!(result["report"]["tables"]["log_entries"]["identical"], 1);
}

#[tokio::test]
async fn preview_reports_new_identical_and_conflicting_rows_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    seeded(&conn);
    let mut backup = crate::personal_export::backup(&conn, "test").unwrap();
    backup["tables"]["weigh_ins"][0]["kg"] = 81.5.into();
    backup["tables"]["weigh_ins"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
        "id": "new-weight", "user_id": "test", "measured_at": "2026-01-02T12:00:00Z",
        "local_date": "2026-01-02", "time_zone": "UTC", "kg": 80.5,
        "updated_at": "2026-01-02T12:00:00Z", "deleted_at": null}));
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: database.clone().into(),
        user_id: "test".into(),
    });
    let (status, report) = post(
        &router,
        "/api/v1/data/restore/preview",
        serde_json::json!({"backup": backup}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["tables"]["weigh_ins"]["new"], 1);
    assert_eq!(report["tables"]["weigh_ins"]["kept"], 1);
    assert_eq!(report["tables"]["log_entries"]["identical"], 1);
    assert_eq!(report["tables"]["foods"]["identical"], 1);
    assert_eq!(report["conflict_total"], 1);
    assert_eq!(report["unresolved"], 1);
    let conflict = &report["conflicts"][0];
    assert_eq!(conflict["differing"], serde_json::json!(["kg"]));
    assert_eq!(conflict["existing"]["kg"], 80.0);
    assert_eq!(conflict["incoming"]["kg"], 81.5);
    assert_eq!(conflict["replaceable"], true);
    let conn = tracker_db::open_existing(&database).unwrap();
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM weigh_ins", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn restore_requires_a_decision_for_every_conflict_then_applies_it() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    seeded(&conn);
    let mut backup = crate::personal_export::backup(&conn, "test").unwrap();
    backup["tables"]["weigh_ins"][0]["kg"] = 81.5.into();
    drop(conn);
    let router = crate::request_context::fixture_app(crate::Owner {
        database: database.clone().into(),
        user_id: "test".into(),
    });
    let kg = || {
        tracker_db::open_existing(&database)
            .unwrap()
            .query_row("SELECT kg FROM weigh_ins WHERE id='weight'", [], |r| {
                r.get::<_, f64>(0)
            })
            .unwrap()
    };
    let (status, body) = post(
        &router,
        "/api/v1/data/restore",
        serde_json::json!({"confirmation": "RESTORE", "backup": backup}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, "1 conflicts still need a decision");
    assert_eq!(kg(), 80.0);
    let keep = serde_json::json!({"confirmation": "RESTORE", "backup": backup,
        "resolutions": {"choices": {"weigh_ins:0": "keep"}}});
    assert_eq!(
        post(&router, "/api/v1/data/restore", keep).await.0,
        StatusCode::OK
    );
    assert_eq!(kg(), 80.0);
    let replace = serde_json::json!({"confirmation": "RESTORE", "backup": backup,
        "resolutions": {"default": "replace"}});
    let (status, result) = post(&router, "/api/v1/data/restore", replace).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["report"]["tables"]["weigh_ins"]["replaced"], 1);
    assert_eq!(kg(), 81.5);
}

#[test]
fn rows_match_by_natural_key_when_ids_differ_after_a_reimport() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    seeded(&conn);
    conn.execute_batch(
        "UPDATE log_entries SET import_key='mf:file:1';
        UPDATE foods SET source='import', source_id='test:My food' WHERE id='mine';",
    )
    .unwrap();
    let backup = crate::personal_export::backup(&conn, "test").unwrap();
    // Simulate a reset followed by a re-import that generated new ids.
    conn.execute_batch(
        "PRAGMA foreign_keys=OFF;
        UPDATE foods SET id='mine-2' WHERE id='mine';
        UPDATE food_nutrients SET food_id='mine-2'; UPDATE portions SET food_id='mine-2';
        UPDATE portions SET id='serving-2';
        UPDATE log_entries SET id='entry-2', food_id='mine-2', portion_id='serving-2';
        UPDATE log_nutrients SET entry_id='entry-2';
        UPDATE weigh_ins SET id='weight-2'; PRAGMA foreign_keys=ON;",
    )
    .unwrap();
    let report = restore(&mut conn, "test", &backup, &Resolutions::default()).unwrap();
    assert_eq!(report.changed(), 0, "nothing should be duplicated");
    assert_eq!(report.conflict_total, 0);
    assert_eq!(report.tables["log_entries"].identical, 1);
    assert_eq!(report.tables["log_nutrients"].identical, 1);
    assert_eq!(report.tables["foods"].identical, 1);
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM log_entries", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM weigh_ins", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn id_collision_with_another_users_row_is_a_conflict_that_can_only_be_kept() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    seeded(&conn);
    let mut backup = crate::personal_export::backup(&conn, "test").unwrap();
    // A different weigh-in of this user whose id belongs to another user's row.
    conn.execute(
        "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
        VALUES ('taken','other','2026-03-01T12:00:00Z','2026-03-01','UTC',60)",
        [],
    )
    .unwrap();
    backup["tables"]["weigh_ins"] = serde_json::json!([{
        "id": "taken", "user_id": "test", "measured_at": "2026-04-01T12:00:00Z",
        "local_date": "2026-04-01", "time_zone": "UTC", "kg": 70.0,
        "updated_at": "2026-04-01T12:00:00Z", "deleted_at": null}]);
    let report = preview(&mut conn, "test", &backup).unwrap();
    assert_eq!(report.conflict_total, 1);
    assert!(!report.conflicts[0].replaceable);
    assert!(
        report.conflicts[0].existing.is_empty(),
        "Foreign personal data must not appear in review"
    );
    assert_eq!(report.conflicts[0].differing, vec!["ownership"]);
    let replace = Resolutions {
        default: Some(Choice::Replace),
        choices: HashMap::new(),
    };
    restore(&mut conn, "test", &backup, &replace).unwrap();
    let owner: String = conn
        .query_row("SELECT user_id FROM weigh_ins WHERE id='taken'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(owner, "other");
}

#[test]
fn foreign_recipe_ingredient_ids_are_neither_disclosed_nor_replaced() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    seeded(&conn);
    conn.execute_batch("INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('mine-recipe','test','mine',100,1),('other-recipe','other','theirs',100,1);
        INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES ('mine-child','mine-recipe','reference',100,0),('taken-child','other-recipe','theirs',77,0);").unwrap();
    let mut backup = crate::personal_export::backup(&conn, "test").unwrap();
    backup["tables"]["recipe_ingredients"][0]["id"] = "taken-child".into();
    backup["tables"]["recipe_ingredients"][0]["position"] = 1.into();
    let report = preview(&mut conn, "test", &backup).unwrap();
    assert_eq!(report.conflict_total, 1);
    assert!(!report.conflicts[0].replaceable);
    assert!(report.conflicts[0].existing.is_empty());
    restore(
        &mut conn,
        "test",
        &backup,
        &Resolutions {
            default: Some(Choice::Replace),
            choices: HashMap::new(),
        },
    )
    .unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT grams FROM recipe_ingredients WHERE id='taken-child'",
            [],
            |r| r.get::<_, f64>(0)
        )
        .unwrap(),
        77.0
    );
}

#[test]
fn recovery_cannot_attach_guessed_foreign_dependencies() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    seeded(&conn);
    let mut backup = crate::personal_export::backup(&conn, "test").unwrap();
    backup["tables"]["log_entries"][0]["food_id"] = "theirs".into();
    assert!(preview(&mut conn, "test", &backup).is_err());
    assert!(restore(&mut conn, "test", &backup, &keep_all()).is_err());
}

#[test]
fn restores_backups_larger_than_one_hundred_thousand_rows() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('test');
        INSERT INTO foods(id,user_id,source,name) VALUES ('food','test','custom','Food');",
    )
    .unwrap();
    let nutrients: i64 = conn
        .query_row("SELECT COUNT(*) FROM nutrients", [], |r| r.get(0))
        .unwrap();
    let entries = 100_000 / nutrients + 100;
    for i in 0..entries {
        conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES (?1,'test','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC')", [format!("e{i}")]).unwrap();
    }
    conn.execute(
        "INSERT INTO log_nutrients SELECT e.id, n.key, 1 FROM log_entries e, nutrients n",
        [],
    )
    .unwrap();
    let backup = crate::personal_export::backup(&conn, "test").unwrap();
    conn.execute_batch("DELETE FROM log_entries; DELETE FROM foods;")
        .unwrap();
    let report = restore(&mut conn, "test", &backup, &keep_all()).unwrap();
    assert!(report.changed() > 100_000);
}

#[test]
fn late_foreign_key_failure_rolls_back_every_insert() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    let before = crate::personal_export::backup(&conn, "test").unwrap();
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
    assert!(restore(&mut conn, "test", &invalid, &keep_all()).is_err());
    assert_eq!(
        crate::personal_export::backup(&conn, "test").unwrap(),
        before
    );
}

#[test]
fn backups_tagged_before_the_macro_tracker_rename_still_restore() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('test');
        INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
            VALUES ('weight','test','2026-01-01T12:00:00Z','2026-01-01','UTC',70);",
    )
    .unwrap();
    let mut backup = crate::personal_export::backup(&conn, "test").unwrap();
    assert_eq!(backup["format"], "macro-tracker-user-backup-v1");
    backup["format"] = "fitness-tracker-user-backup-v1".into();
    assert!(restore(&mut conn, "test", &backup, &keep_all()).is_ok());
    backup["format"] = "other-tracker-user-backup-v1".into();
    assert!(restore(&mut conn, "test", &backup, &keep_all()).is_err());
}

#[test]
fn malformed_or_cross_user_backup_cannot_partially_restore() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    let original = crate::personal_export::backup(&conn, "test").unwrap();
    let mut invalid = original.clone();
    invalid["tables"]["weigh_ins"] = serde_json::json!([{"id": "bad"}]);
    assert!(restore(&mut conn, "test", &invalid, &keep_all()).is_err());
    invalid = original.clone();
    invalid["user_id"] = "other".into();
    assert!(restore(&mut conn, "test", &invalid, &keep_all()).is_err());
    assert_eq!(
        crate::personal_export::backup(&conn, "test").unwrap(),
        original
    );
}
