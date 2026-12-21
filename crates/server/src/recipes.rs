//! Recipe transport, source evidence validation and editable Library recipes.
use crate::food_api::Food;
use crate::request_context::{CreatedEntry, no_content_or_not_found};
use crate::{AppState, Owner, ai};
use axum::{Json, Router, extract::Path, http::StatusCode, routing::get};
use serde::Deserialize;

#[derive(Deserialize)]
struct RecipeItem {
    food_id: String,
    portion_id: String,
    quantity: f64,
    #[serde(default)]
    source: Option<tracker_db::recipes::IngredientSource>,
}

#[derive(Deserialize)]
struct NewRecipe {
    name: String,
    cooked_grams: f64,
    servings: f64,
    #[serde(default)]
    item_yield: Option<tracker_db::recipes::ItemYield>,
    #[serde(default)]
    import_source: Option<tracker_db::recipes::RecipeSource>,
    /// Links a newly created recipe to the Tandoor recipe it was imported from.
    #[serde(default)]
    tandoor: Option<crate::tandoor::LinkInput>,
    ingredients: Vec<RecipeItem>,
}

fn validate_recipe_url(url: &str) -> Result<(), StatusCode> {
    let parsed = reqwest::Url::parse(url).map_err(|_| StatusCode::BAD_REQUEST)?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || url.len() > 2048
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(())
}

fn validate_recipe_source(recipe: &NewRecipe) -> Result<(), StatusCode> {
    use tracker_db::recipes::RecipeSource;
    match &recipe.import_source {
        Some(RecipeSource::Url { url }) => {
            validate_recipe_url(url)?;
        }
        Some(RecipeSource::Photo { image }) => {
            ai::image_parts(image)?;
        }
        None => {}
    }
    if recipe.tandoor.as_ref().is_some_and(|link| !link.valid()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if recipe.ingredients.iter().any(|item| {
        item.source.as_ref().is_some_and(|source| {
            source.text.len() > 2000
                || source
                    .grams
                    .is_some_and(|grams| !grams.is_finite() || grams < 0.0)
        })
    }) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(())
}

#[derive(Deserialize)]
struct RecipeReferenceUrl {
    url: String,
}

async fn set_recipe_reference_url(
    state: Owner,
    Path(id): Path<String>,
    Json(payload): Json<RecipeReferenceUrl>,
) -> Result<StatusCode, StatusCode> {
    let url = payload.url.trim().to_string();
    if !url.is_empty() {
        validate_recipe_url(&url)?;
    }
    let found = state
        .db(move |conn, user_id| {
            tracker_db::recipes::set_reference_url(
                conn,
                user_id,
                &id,
                if url.is_empty() { None } else { Some(&url) },
            )
        })
        .await?;
    no_content_or_not_found(found)
}

async fn get_recipe(
    state: Owner,
    Path(id): Path<String>,
) -> Result<Json<tracker_db::recipes::RecipeDetail>, StatusCode> {
    state
        .db(move |conn, user_id| tracker_db::recipes::get(conn, user_id, &id))
        .await?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Deserialize)]
struct EditRecipe {
    #[serde(flatten)]
    recipe: NewRecipe,
    revise_history: bool,
    #[serde(default)]
    use_ingredient_nutrition: bool,
    /// Approving a pulled Tandoor version accepts it as the new baseline.
    #[serde(default)]
    tandoor_update_id: Option<String>,
}

async fn edit_recipe(
    state: Owner,
    Path(id): Path<String>,
    Json(payload): Json<EditRecipe>,
) -> Result<StatusCode, StatusCode> {
    validate_recipe_source(&payload.recipe)?;
    let found = state
        .db(move |conn, user_id| {
            let items: Vec<_> = payload
                .recipe
                .ingredients
                .iter()
                .map(|item| tracker_db::recipes::RecipeIngredient {
                    food_id: &item.food_id,
                    portion_id: &item.portion_id,
                    quantity: item.quantity,
                    source: item.source.as_ref(),
                })
                .collect();
            let found = tracker_db::recipes::update(
                conn,
                &tracker_db::recipes::RecipeUpdate {
                    revise_history: payload.revise_history,
                    use_ingredient_nutrition: payload.use_ingredient_nutrition,
                    metadata: tracker_db::recipes::MetadataUpdate::Replace,
                    ..tracker_db::recipes::RecipeUpdate::new(
                        &id,
                        tracker_db::recipes::RecipeInput {
                            items: payload.recipe.item_yield.as_ref(),
                            source: payload.recipe.import_source.as_ref(),
                            ..tracker_db::recipes::RecipeInput::new(
                                user_id,
                                &payload.recipe.name,
                                payload.recipe.cooked_grams,
                                payload.recipe.servings,
                                &items,
                            )
                        },
                    )
                },
            )?;
            if let (true, Some(update)) = (found, &payload.tandoor_update_id) {
                tracker_db::tandoor::accept_update(conn, user_id, update, &id)?;
            }
            Ok(found)
        })
        .await?;
    no_content_or_not_found(found)
}

async fn list_recipes(state: Owner) -> Result<Json<Vec<Food>>, StatusCode> {
    let recipes = state
        .db(move |conn, user_id| tracker_db::recipes::list(conn, user_id))
        .await?;
    Ok(Json(recipes.into_iter().map(Food::from).collect()))
}

async fn create_recipe(
    state: Owner,
    Json(recipe): Json<NewRecipe>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    validate_recipe_source(&recipe)?;
    let food_id = state
        .db(move |conn, user_id| {
            let ingredients: Vec<_> = recipe
                .ingredients
                .iter()
                .map(|item| tracker_db::recipes::RecipeIngredient {
                    food_id: &item.food_id,
                    portion_id: &item.portion_id,
                    quantity: item.quantity,
                    source: item.source.as_ref(),
                })
                .collect();
            let food_id = tracker_db::recipes::create(
                conn,
                &tracker_db::recipes::RecipeInput {
                    items: recipe.item_yield.as_ref(),
                    source: recipe.import_source.as_ref(),
                    ..tracker_db::recipes::RecipeInput::new(
                        user_id,
                        &recipe.name,
                        recipe.cooked_grams,
                        recipe.servings,
                        &ingredients,
                    )
                },
            )?;
            if let Some(link) = &recipe.tandoor {
                tracker_db::tandoor::link(
                    conn,
                    user_id,
                    &food_id,
                    link.recipe_id,
                    &link.fingerprint,
                )?;
            }
            Ok(food_id)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id: food_id })))
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/recipes",
            get(list_recipes)
                .post(create_recipe)
                .layer(axum::extract::DefaultBodyLimit::max(8_200_000)),
        )
        .route(
            "/api/v1/recipes/{id}",
            get(get_recipe)
                .put(edit_recipe)
                .layer(axum::extract::DefaultBodyLimit::max(8_200_000)),
        )
        .route(
            "/api/v1/recipes/{id}/reference-url",
            axum::routing::put(set_recipe_reference_url),
        )
}
#[cfg(test)]
mod tests {
    #[test]
    fn browser_recipe_nutrition_uses_shared_derivation_examples() {
        use tracker_core::portions::NutrientProfile;
        use tracker_core::recipes::{Ingredient, derive_profile};

        #[derive(serde::Deserialize)]
        struct Source {
            grams: f64,
            nutrients: NutrientProfile,
        }
        #[derive(serde::Deserialize)]
        struct Example {
            name: String,
            cooked_grams: f64,
            ingredients: Vec<Source>,
            expected: NutrientProfile,
        }
        let examples: Vec<Example> = serde_json::from_str(include_str!(
            "../../../web/src/lib/recipes/recipe-nutrition-examples.json"
        ))
        .unwrap();
        for example in examples {
            let ingredients: Vec<_> = example
                .ingredients
                .iter()
                .map(|source| Ingredient {
                    profile: &source.nutrients,
                    grams: source.grams,
                })
                .collect();
            let actual = derive_profile(&ingredients, example.cooked_grams).unwrap();
            assert_eq!(
                actual.keys().collect::<Vec<_>>(),
                example.expected.keys().collect::<Vec<_>>(),
                "{}: unknown nutrients must stay absent",
                example.name
            );
            for (key, expected) in example.expected {
                assert!(
                    (actual[&key] - expected).abs() < 1e-10,
                    "{}: {key}",
                    example.name
                );
            }
        }
    }

    use super::{NewRecipe, validate_recipe_source};
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use std::sync::Arc;
    use tower::ServiceExt;
    use tracker_core::food::FoodSource;
    use tracker_db::foods;
    #[test]
    fn recipe_source_validation_rejects_unsafe_links_and_images() {
        let mut payload =
            serde_json::json!({"name":"Recipe","cooked_grams":100,"servings":1,"ingredients":[]});
        assert!(
            validate_recipe_source(&serde_json::from_value::<NewRecipe>(payload.clone()).unwrap())
                .is_ok()
        );
        for source in [
            serde_json::json!({"kind":"url","url":"javascript:alert(1)"}),
            serde_json::json!({"kind":"url","url":"https://user:password@example.com/recipe"}),
            serde_json::json!({"kind":"photo","image":"data:image/svg+xml;base64,PHN2Zz4="}),
            serde_json::json!({"kind":"photo","image":"data:image/png;base64,bm90IGEgcGhvdG8="}),
        ] {
            payload["import_source"] = source;
            assert!(
                validate_recipe_source(
                    &serde_json::from_value::<NewRecipe>(payload.clone()).unwrap()
                )
                .is_err()
            );
        }
        payload["import_source"] = serde_json::Value::Null;
        payload["ingredients"] = serde_json::json!([{"food_id":"food","portion_id":"1g","quantity":100,
            "source":{"text":"100 g flour","grams":-1}}]);
        assert!(
            validate_recipe_source(&serde_json::from_value::<NewRecipe>(payload).unwrap()).is_err()
        );
    }
    #[tokio::test]
    async fn recipe_can_be_created_and_searched_as_a_food() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        let ingredient = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Cnf,
                source_id: Some("ingredient".into()),
                name: "Carrot".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 40.0)],
                portions: vec![foods::NewPortion {
                    name: "1 medium".into(),
                    grams: 100.0,
                    is_label_serving: false,
                }],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let portion = foods::portions(&conn, &ingredient).unwrap().remove(0).id;
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({ "name":"Carrot soup", "cooked_grams":200.0,
            "servings":2.0, "item_yield":{"label":"cup","count":4.0},
            "import_source":{"kind":"url","url":"https://example.com/carrot-soup"},
            "ingredients":[{"food_id":ingredient,"portion_id":portion,"quantity":2.0,
                "source":{"text":"2 medium carrots (200 g)","grams":200.0}}] });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/recipes")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        let id = created["id"].as_str().unwrap();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/recipes/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let recipe: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(recipe["item_yield"]["label"], "cup");
        assert_eq!(recipe["item_yield"]["count"], 4.0);
        assert_eq!(
            recipe["import_source"]["url"],
            "https://example.com/carrot-soup"
        );
        assert_eq!(
            recipe["ingredients"][0]["source"]["text"],
            "2 medium carrots (200 g)"
        );
        assert_eq!(recipe["ingredients"][0]["source"]["grams"], 200.0);
        assert_eq!(recipe["ingredients"][0]["nutrients"]["energy"], 40.0);
        assert!(recipe["ingredients"][0]["nutrients"]["fat"].is_null());
        for (url, expected) in [
            ("javascript:alert(1)", StatusCode::BAD_REQUEST),
            (
                " https://example.com/manual-reference ",
                StatusCode::NO_CONTENT,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri(format!("/api/v1/recipes/{id}/reference-url"))
                        .header("content-type", "application/json")
                        .body(Body::from(serde_json::json!({"url":url}).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
        // Cookbook provenance can exceed Axum's default 2 MiB body limit.
        use base64::Engine;
        let mut bytes = vec![0; 1_600_000];
        bytes[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        let image = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        );
        let mut photo_payload = payload.clone();
        photo_payload["import_source"] = serde_json::json!({"kind":"photo","image":image});
        photo_payload["revise_history"] = serde_json::json!(false);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/v1/recipes/{id}"))
                    .header("content-type", "application/json")
                    .body(Body::from(photo_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/recipes/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let photo: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 3_000_000).await.unwrap())
                .unwrap();
        assert_eq!(photo["import_source"]["image"], image);
        assert_eq!(
            photo["reference_url"],
            "https://example.com/manual-reference"
        );
        assert_eq!(
            photo["ingredients"][0]["source"]["text"],
            "2 medium carrots (200 g)"
        );
        let response = router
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
        assert_eq!(detail["portions"][0]["grams"], 100.0);
        assert_eq!(detail["portions"][1]["name"], "1 cup");
        assert_eq!(detail["portions"][1]["grams"], 50.0);
        assert_eq!(detail["nutrients"][0]["amount_per_100g"], 40.0);
    }
}
