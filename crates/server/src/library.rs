//! Durable, sequential background recipe reconstruction and library management.
use crate::request_context::OwnerState as State;
use crate::{AppState, Food, with_db};
use axum::{
    Json, Router,
    extract::Path,
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use tracker_db::{
    foods, library,
    rusqlite::{OptionalExtension, params},
};
use tracker_import::macrofactor_library::LibraryRow;

#[derive(Serialize)]
struct Library {
    foods: Vec<LibraryFood>,
    staging: Vec<library::ImportItem>,
}
#[derive(Serialize)]
struct LibraryFood {
    #[serde(flatten)]
    food: Food,
    serving: library::ServingSummary,
}

async fn list(State(state): State<AppState>) -> Result<Json<Library>, StatusCode> {
    let user = state.user_id.clone();
    with_db(state, move |conn| {
        Ok(Json(Library {
            foods: library::foods(conn, &user)?
                .into_iter()
                .map(|food| {
                    let serving = library::serving_summary(conn, &food)?;
                    Ok(LibraryFood {
                        food: Food::from(food),
                        serving,
                    })
                })
                .collect::<tracker_db::rusqlite::Result<Vec<_>>>()?,
            staging: library::imports(conn, &user)?,
        }))
    })
    .await
}
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    let user = state.user_id.clone();
    if with_db(state, move |conn| library::delete(conn, &user, &id)).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}
#[derive(Deserialize)]
struct Retry {
    grams: Option<f64>,
    servings: Option<f64>,
    name: Option<String>,
}
async fn retry(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(request): Json<Retry>,
) -> Result<StatusCode, StatusCode> {
    let user = state.user_id.clone();
    let found = with_db(state,move |conn| {
        let item = library::imports(conn,&user)?.into_iter().find(|item| item.id == id && item.state == "needs_review");
        let Some(item) = item else { return Ok(false); };
        if item.food_id.is_some() || (item.category == "recipe" && request.grams.is_none() && request.name.is_none() && request.servings.is_none()) {
            conn.execute("UPDATE library_imports SET state='pending',error='',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2",params![id,user.as_ref()])?;
        } else {
            let mut row: LibraryRow = serde_json::from_str(&item.payload).map_err(|e| tracker_db::rusqlite::Error::InvalidParameterName(e.to_string()))?;
            if row.recipe != (item.category == "recipe") { return Err(tracker_db::rusqlite::Error::InvalidParameterName("Cannot change staged category".into())); }
            let renamed = row.name != item.name;
            if let Some(name) = request.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) { row.name = name.to_owned(); }
            if request.grams.is_some() { row.grams = request.grams; }
            if let Some(servings) = request.servings { row.servings = servings; }
            tracker_import::macrofactor_library::save(conn,&user,&[row]).map_err(|e| tracker_db::rusqlite::Error::InvalidParameterName(e.to_string()))?;
            if renamed { conn.execute("UPDATE library_imports SET state='dismissed' WHERE id=?1 AND user_id=?2",params![id,user.as_ref()])?; }
        }
        Ok(true)
    }).await?;
    if found {
        Ok(StatusCode::ACCEPTED)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}
async fn dismiss(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    let user = state.user_id.clone();
    let found = with_db(state,move |conn| Ok(conn.execute("UPDATE library_imports SET state='dismissed',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2 AND food_id IS NULL",params![id,user.as_ref()])? > 0)).await?;
    if found {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}
async fn staged(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<library::ImportItem>, StatusCode> {
    let user = state.user_id.clone();
    with_db(state, move |conn| library::imports(conn, &user))
        .await?
        .into_iter()
        .find(|item| item.id == id)
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn import_reference(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Option<LibraryRow>>, StatusCode> {
    let user = state.user_id.clone();
    let payload = with_db(state, move |conn| {
        conn.query_row(
        "SELECT payload FROM library_imports WHERE food_id=?1 AND user_id=?2 AND category='custom'",
        params![id,user.as_ref()], |r| r.get::<_,String>(0)).optional()
    })
    .await?;
    let row = payload
        .map(|payload| serde_json::from_str(&payload))
        .transpose()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(row))
}

pub fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/library", get(list))
        .route("/api/v1/library/foods/{id}", axum::routing::delete(delete))
        .route("/api/v1/library/staging/{id}/retry", post(retry))
        .route("/api/v1/library/staging/{id}", get(staged).delete(dismiss))
        .route("/api/v1/library/foods/{id}/import", get(import_reference))
}

/// Start once after migrations and AI initialization. Interrupted rows resume;
/// failures stop in staging rather than endlessly spending tokens on retries.
pub async fn start(state: AppState) -> Result<(), StatusCode> {
    with_db(state.clone(), move |conn| {
        conn.execute(
            "UPDATE library_imports SET state='pending' WHERE state='running'",
            [],
        )?;
        Ok(())
    })
    .await?;
    tokio::spawn(async move {
        loop {
            match with_db(state.clone(), library::claim_any).await {
                Ok(Some((user, item))) => {
                    let mut owner = state.clone();
                    owner.user_id = user.into();
                    if let Err(error) = crate::ai_debug::USER
                        .scope(owner.user_id.to_string(), reconstruct(owner.clone(), &item))
                        .await
                    {
                        let user = owner.user_id.clone();
                        let id = item.id.clone();
                        let _ = with_db(owner, move |conn| library::fail(conn, &user, &id, &error))
                            .await;
                    }
                }
                Ok(None) | Err(_) => tokio::time::sleep(std::time::Duration::from_secs(2)).await,
            }
        }
    });
    Ok(())
}

async fn reconstruct(state: AppState, item: &library::ImportItem) -> Result<(), String> {
    let row: LibraryRow =
        serde_json::from_str(&item.payload).map_err(|_| "Invalid stored workbook row")?;
    let text = if !row.ingredients.trim().is_empty() {
        row.ingredients.clone()
    } else {
        row.notes
            .strip_prefix("Ingredients: ")
            .unwrap_or("")
            .split("\nStep ")
            .next()
            .unwrap_or("")
            .to_owned()
    };
    if text.trim().is_empty() || text.len() > 20_000 {
        return Err(
            "Missing ingredient text or recipe is too long. Edit the recipe manually.".into(),
        );
    }
    let proposals = crate::describe::proposals(state.clone(),&text).await
        .map_err(|(code,_)| format!("Describe AI could not reconstruct ingredients ({code}). Check Settings → AI and retry, or edit manually."))?;
    apply(state, item, proposals).await
}

async fn apply(
    state: AppState,
    item: &library::ImportItem,
    proposals: Vec<crate::describe::Proposal>,
) -> Result<(), String> {
    let user = state.user_id.clone();
    let item = item.clone();
    with_db(state,move |conn| {
        let tx = conn.transaction()?;
        // Staged recipes can be rebuilt directly from their ingredient list.
        if item.food_id.is_none() {
            let active: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM library_imports WHERE id=?1 AND user_id=?2 AND state='running')", params![item.id,user.as_ref()], |r| r.get(0))?;
            if !active { return Ok(Ok(())); }
            let mut row: LibraryRow = serde_json::from_str(&item.payload).map_err(|e| tracker_db::rusqlite::Error::InvalidParameterName(e.to_string()))?;
            let ingredients = match resolve(&tx, &user, "", &proposals) {
                Ok(ingredients) if !ingredients.is_empty() => ingredients,
                Ok(_) => return Ok(Err("No ingredients reconstructed".into())),
                Err(error) => return Ok(Err(error)),
            };
            row.grams = Some(ingredients.iter().map(|(_, grams)| grams).sum());
            if !row.servings.is_finite() || row.servings <= 0.0 { row.servings = 1.0; }
            if row.nutrients.is_empty() {
                for (id, grams) in &ingredients {
                    for (key, amount) in foods::nutrients(&tx, id)? {
                        *row.nutrients.entry(key).or_default() += amount * grams / 100.0;
                    }
                }
            }
            // save() refuses queued rows; release this row within the same
            // transaction so its normal identity/collision checks still apply.
            tx.execute("UPDATE library_imports SET state='needs_review' WHERE id=?1", [&item.id])?;
            tx.commit()?;
            tracker_import::macrofactor_library::save(conn, &user, &[row]).map_err(|e| tracker_db::rusqlite::Error::InvalidParameterName(e.to_string()))?;
            let food: Option<String> = conn.query_row("SELECT food_id FROM library_imports WHERE id=?1", [&item.id], |r| r.get(0))?;
            let Some(food) = food else { return Ok(Err("Import could not be saved. Check the staging error.".into())); };
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM recipe_ingredients WHERE recipe_id=?1", [&food])?;
            for (position, (id, grams)) in ingredients.iter().enumerate() {
                tx.execute("INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES (?1,?2,?3,?4,?5)", params![uuid::Uuid::now_v7().to_string(),food,id,grams,position])?;
            }
            tx.execute("UPDATE library_imports SET state='needs_review',error='Ingredients imported with AI. Yield uses the total ingredient mass; review matches and amounts.' WHERE id=?1", [&item.id])?;
            tx.commit()?;
            return Ok(Ok(()));
        }
        // Editing, deleting or resetting during an AI call wins over its result.
        let food: Option<String> = tx.query_row("SELECT i.food_id FROM library_imports i JOIN foods f ON f.id=i.food_id WHERE i.id=?1 AND i.user_id=?2 AND i.state='running' AND f.deleted_at IS NULL",params![item.id,user.as_ref()],|r| r.get(0)).optional()?;
        let Some(food) = food else { return Ok(Ok(())); };
        let ingredients = match resolve(&tx,&user,&food,&proposals) {
            Ok(ingredients) => ingredients,
            Err(error) => return Ok(Err(error)),
        };
        let recipe: String = tx.query_row("SELECT id FROM recipes WHERE food_id=?1 AND user_id=?2 AND deleted_at IS NULL",params![food,user.as_ref()],|r| r.get(0))?;
        tx.execute("UPDATE recipe_ingredients SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE recipe_id=?1 AND deleted_at IS NULL",[&recipe])?;
        for (position,(id,grams)) in ingredients.iter().enumerate() {
            tx.execute("INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES (?1,?2,?3,?4,?5)",params![uuid::Uuid::now_v7().to_string(),recipe,id,grams,position])?;
        }
        // No nutrient or diary writes. Even successful AI results remain reviewable.
        tx.execute("UPDATE library_imports SET state='needs_review',error='Ingredients reconstructed automatically. Review matches and amounts, including ordinary catalogue ranking where no classifier choice was available. Exported nutrition remains authoritative.',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",[item.id])?;
        tx.commit()?;
        Ok(Ok(()))
    }).await.map_err(|_| "Could not save reconstructed ingredients. Retry from Library staging.".to_owned())?
}

fn resolve(
    conn: &tracker_db::rusqlite::Connection,
    user: &str,
    recipe: &str,
    proposals: &[crate::describe::Proposal],
) -> Result<Vec<(String, f64)>, String> {
    proposals.iter().map(|p| {
        let id = p.classifier.food_id.as_ref().or_else(|| p.matches.first().map(|food| &food.id))
            .ok_or_else(|| format!("{}: no catalogue match; edit manually",p.search))?;
        if id == recipe { return Err("Recipe cannot contain itself".into()); }
        let allowed: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM foods WHERE id=?1 AND (user_id IS NULL OR user_id=?2) AND deleted_at IS NULL AND library_hidden=0)",params![id,user],|r| r.get(0)).map_err(|e| e.to_string())?;
        if !allowed { return Err("Unavailable ingredient".into()); }
        let unit = p.unit.trim().to_lowercase();
        let mass = match unit.as_str() {
            "g" | "gram" | "grams" => 1.0,
            "oz" | "ounce" | "ounces" => 28.349523125,
            "kg" | "kilogram" | "kilograms" => 1000.0,
            _ => {
                let portions = foods::portions(conn,id).map_err(|e| e.to_string())?;
                let matching: Vec<_> = portions.iter().filter(|portion| portion.name.to_lowercase() == format!("1 {unit}") || portion.name.to_lowercase() == unit).collect();
                if matching.len()!=1 { return Err(format!("{}: no unambiguous {} portion",p.search,unit)); }
                matching[0].grams
            }
        };
        let grams = mass*p.amount;
        if !grams.is_finite() || grams<=0.0 { return Err("Invalid ingredient mass".into()); }
        Ok((id.clone(),grams))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    fn row() -> LibraryRow {
        LibraryRow {
            name: "Soup".into(),
            recipe: true,
            grams: Some(200.0),
            servings: 2.0,
            serving: String::new(),
            notes: "Ingredients: 200 g beans\nStep 1: Simmer".into(),
            ingredients: "200 g beans".into(),
            nutrients: std::collections::BTreeMap::from([("energy".into(), 800.0)]),
        }
    }
    fn proposal(id: &str) -> crate::describe::Proposal {
        crate::describe::Proposal {
            search: "beans".into(),
            amount: 200.0,
            unit: "g".into(),
            source_text: "200 g beans".into(),
            source_grams: Some(200.0),
            matches: vec![Food {
                id: id.into(),
                name: "Beans".into(),
                brand: None,
                source: "cnf".into(),
            }],
            classifier: crate::food_classifier::Recommendation::skipped(
                crate::food_classifier::Status::Disabled,
            ),
            parsing: None,
        }
    }
    #[tokio::test]
    async fn background_reconstruction_preserves_exported_nutrition_until_explicit_switch() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let bean = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: tracker_core::food::FoodSource::Cnf,
                source_id: None,
                name: "Beans".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        tracker_import::macrofactor_library::save(&mut conn, "user", &[row()]).unwrap();
        let item = library::claim(&mut conn, "user").unwrap().unwrap();
        let food = item.food_id.clone().unwrap();
        let state = AppState {
            database: database.clone().into(),
            user_id: "user".into(),
        };
        assert!(library::claim(&mut conn, "user").unwrap().is_none());
        let mut missing = proposal(&bean);
        missing.matches.clear();
        let error = apply(state.clone(), &item, vec![missing])
            .await
            .unwrap_err();
        library::fail(&conn, "user", &item.id, &error).unwrap();
        assert!(
            library::imports(&conn, "user").unwrap()[0]
                .error
                .contains("no catalogue match")
        );
        assert!(
            tracker_db::recipes::get(&conn, "user", &food)
                .unwrap()
                .unwrap()
                .ingredients[0]
                .name
                .starts_with("Exported nutrient snapshot:")
        );
        conn.execute(
            "UPDATE library_imports SET state='pending' WHERE id=?1",
            [&item.id],
        )
        .unwrap();
        let item = library::claim(&mut conn, "user").unwrap().unwrap();
        apply(state.clone(), &item, vec![proposal(&bean)])
            .await
            .unwrap();
        assert_eq!(foods::nutrients(&conn, &food).unwrap()[0].1, 400.0);
        let detail = tracker_db::recipes::get(&conn, "user", &food)
            .unwrap()
            .unwrap();
        assert_eq!(detail.nutrition_basis, "exported");
        assert_eq!(detail.ingredients[0].food_id, bean);
        assert_eq!(detail.ingredients[0].grams, 200.0);
        assert_eq!(
            library::imports(&conn, "user").unwrap()[0].state,
            "needs_review"
        );
        let ingredient = [tracker_db::recipes::RecipeIngredient {
            food_id: &bean,
            portion_id: foods::GRAMS_1_ID,
            quantity: 200.0,
            source: None,
        }];
        assert!(
            tracker_db::recipes::update(
                &mut conn,
                "user",
                &food,
                "Soup",
                200.0,
                2.0,
                &ingredient,
                false
            )
            .unwrap()
        );
        assert_eq!(foods::nutrients(&conn, &food).unwrap()[0].1, 400.0);
        assert!(library::imports(&conn, "user").unwrap().is_empty());
        assert!(
            tracker_db::recipes::update_with_basis(
                &mut conn,
                "user",
                &food,
                "Soup",
                200.0,
                2.0,
                &ingredient,
                false,
                true
            )
            .unwrap()
        );
        assert_eq!(foods::nutrients(&conn, &food).unwrap()[0].1, 100.0);
        assert_eq!(
            tracker_db::recipes::get(&conn, "user", &food)
                .unwrap()
                .unwrap()
                .export_notes,
            detail.export_notes
        );
        // Late AI results must not replace manually reviewed ingredients/nutrition.
        apply(state, &item, vec![proposal("invented")])
            .await
            .unwrap();
        assert_eq!(foods::nutrients(&conn, &food).unwrap()[0].1, 100.0);
    }

    #[tokio::test]
    async fn library_api_lists_only_user_foods_and_stages_corrections_and_deletion() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,user_id,source,name) VALUES ('mine','user','import','Meal'),('theirs','other','import','Meal'),('ref',NULL,'cnf','Reference');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone) VALUES ('entry','user','mine',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
            INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',123);").unwrap();
        let mut bad = row();
        bad.grams = None;
        tracker_import::macrofactor_library::save(&mut conn, "user", &[bad]).unwrap();
        let item = library::imports(&conn, "user").unwrap().remove(0);
        let router = crate::app(AppState {
            database: database.into(),
            user_id: "user".into(),
        });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/library")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let result: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 100000).await.unwrap()).unwrap();
        assert_eq!(result["foods"].as_array().unwrap().len(), 1);
        assert_eq!(
            result["foods"][0]["serving"]["label"],
            "Per 100 g (no named serving)"
        );
        assert_eq!(
            result["foods"][0]["serving"]["nutrients"],
            serde_json::json!({})
        );
        assert_eq!(result["staging"][0]["state"], "needs_review");
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/library/staging/{}/retry", item.id))
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let queued = library::imports(&conn, "user").unwrap().remove(0);
        assert_eq!(queued.state, "pending");
        assert!(queued.food_id.is_none());
        assert!(
            serde_json::from_str::<LibraryRow>(&queued.payload)
                .unwrap()
                .grams
                .is_none()
        );
        let response = router.clone().oneshot(Request::builder().method("PUT").uri("/api/v1/custom-foods/mine").header("content-type","application/json").body(Body::from(r#"{"name":"Edited meal","brand":null,"nutrients":{"energy":200},"portions":[{"name":"1 serving","grams":100,"is_label_serving":true}],"barcodes":[],"revise_history":false}"#)).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            conn.query_row("SELECT source FROM foods WHERE id='mine'", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "import"
        );
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/library")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let result: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 100000).await.unwrap()).unwrap();
        let mine = result["foods"]
            .as_array()
            .unwrap()
            .iter()
            .find(|food| food["id"] == "mine")
            .unwrap();
        assert_eq!(mine["serving"]["grams"], 100.0);
        assert_eq!(mine["serving"]["nutrients"]["energy"], 200.0);
        assert!(mine["serving"]["nutrients"]["fat"].is_null());
        for (id, status) in [
            ("theirs", StatusCode::NOT_FOUND),
            ("ref", StatusCode::NOT_FOUND),
            ("mine", StatusCode::NO_CONTENT),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("DELETE")
                        .uri(format!("/api/v1/library/foods/{id}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status);
        }
        assert_eq!(
            conn.query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id='entry'",
                [],
                |r| r.get::<_, f64>(0)
            )
            .unwrap(),
            123.0
        );
        assert_eq!(
            conn.query_row(
                "SELECT food_id FROM log_entries WHERE id='entry'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "mine"
        );
    }

    #[tokio::test]
    async fn custom_food_correction_keeps_original_reference_after_later_edits() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');")
            .unwrap();
        let mut bad = row();
        bad.recipe = false;
        bad.grams = None;
        bad.serving = "slice".into();
        tracker_import::macrofactor_library::save(&mut conn, "user", &[bad.clone()]).unwrap();
        let item = library::imports(&conn, "user").unwrap().remove(0);
        let router = crate::app(AppState {
            database: database.clone().into(),
            user_id: "user".into(),
        });
        let other = crate::app(AppState {
            database: database.into(),
            user_id: "other".into(),
        });
        let path = format!("/api/v1/library/staging/{}", item.id);
        let response = other
            .clone()
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let response = router
            .clone()
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let mut payload = serde_json::json!({"name":"Corrected soup","nutrients":{"energy":200},"portions":[{"name":"2 slices","grams":60,"is_label_serving":true}],"barcodes":[],"staging_id":item.id});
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
            serde_json::from_slice(&to_bytes(response.into_body(), 100000).await.unwrap()).unwrap();
        let id = created["id"].as_str().unwrap();
        assert!(library::imports(&conn, "user").unwrap().is_empty());
        payload["nutrients"]["energy"] = serde_json::json!(300);
        payload["revise_history"] = serde_json::json!(false);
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
        let path = format!("/api/v1/library/foods/{id}/import");
        let response = router
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let reference: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 100000).await.unwrap()).unwrap();
        assert_eq!(reference, serde_json::to_value(&bad).unwrap());
        let response = other
            .oneshot(Request::builder().uri(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            to_bytes(response.into_body(), 100000)
                .await
                .unwrap()
                .as_ref(),
            b"null"
        );
        assert_eq!(
            tracker_import::macrofactor_library::save(&mut conn, "user", &[bad]).unwrap(),
            0
        );
    }

    #[test]
    fn missing_matches_and_portions_fail_without_inventing_weights() {
        let conn = tracker_db::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO foods(id,source,name) VALUES ('beans','cnf','Beans')",
            [],
        )
        .unwrap();
        let mut p = proposal("beans");
        assert_eq!(resolve(&conn, "user", "recipe", &[p]).unwrap()[0].1, 200.0);
        p = proposal("beans");
        p.unit = "cup".into();
        assert!(
            resolve(&conn, "user", "recipe", &[p])
                .unwrap_err()
                .contains("portion")
        );
        p = proposal("beans");
        p.matches.push(Food {
            id: "another".into(),
            name: "Beans".into(),
            source: "cnf".into(),
            brand: None,
        });
        assert_eq!(
            resolve(&conn, "user", "recipe", &[p]).unwrap()[0].0,
            "beans"
        );
        p = proposal("beans");
        p.matches.clear();
        assert!(
            resolve(&conn, "user", "recipe", &[p])
                .unwrap_err()
                .contains("no catalogue match")
        );
        assert!(resolve(&conn, "user", "beans", &[proposal("beans")]).is_err());
    }
}
