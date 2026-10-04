//! Persist a recipe as a food with derived nutrients and a serving.

use crate::foods::{self, NewFood, NewPortion};
use rusqlite::{Connection, Error, Result, params};
use tracker_core::{food::FoodSource, portions::NutrientProfile, recipes::Ingredient};
use uuid::Uuid;

pub fn list(conn: &Connection, user_id: &str) -> Result<Vec<foods::FoodSummary>> {
    conn.prepare_cached("SELECT f.id,f.name,f.brand,f.source FROM recipes r JOIN foods f ON f.id=r.food_id WHERE r.user_id=?1 AND r.deleted_at IS NULL AND f.deleted_at IS NULL AND f.library_hidden=0 ORDER BY f.name")?
        .query_map([user_id], |row| Ok(foods::FoodSummary { id: row.get(0)?, name: row.get(1)?, brand: row.get(2)?, source: row.get(3)? }))?.collect()
}

#[derive(serde::Serialize)]
pub struct RecipeDetail {
    pub name: String,
    pub cooked_grams: f64,
    pub servings: f64,
    pub item_yield: Option<ItemYield>,
    pub import_source: Option<RecipeSource>,
    pub reference_url: Option<String>,
    pub ingredients: Vec<StoredIngredient>,
    pub export_notes: String,
    pub nutrition_basis: String,
}

#[derive(serde::Serialize)]
pub struct StoredIngredient {
    pub food_id: String,
    pub name: String,
    pub grams: f64,
    pub nutrients: NutrientProfile,
    pub source: Option<IngredientSource>,
}

fn stored_ingredient(conn: &Connection, row: &rusqlite::Row<'_>) -> Result<StoredIngredient> {
    let food_id: String = row.get(0)?;
    let text: String = row.get(3)?;
    let grams: Option<f64> = row.get(4)?;
    Ok(StoredIngredient {
        nutrients: foods::nutrients(conn, &food_id)?.into_iter().collect(),
        food_id,
        name: row.get(1)?,
        grams: row.get(2)?,
        source: if text.is_empty() && grams.is_none() {
            None
        } else {
            Some(IngredientSource { text, grams })
        },
    })
}

pub fn get(conn: &Connection, user_id: &str, food_id: &str) -> Result<Option<RecipeDetail>> {
    use rusqlite::OptionalExtension;
    let recipe = conn.query_row("SELECT r.id,f.name,r.cooked_grams,r.servings FROM recipes r JOIN foods f ON f.id=r.food_id WHERE r.user_id=?1 AND r.food_id=?2 AND r.deleted_at IS NULL AND f.deleted_at IS NULL",
        params![user_id,food_id], |row| Ok((row.get::<_,String>(0)?, row.get(1)?, row.get(2)?, row.get(3)?))).optional()?;
    let Some((id, name, cooked_grams, servings)) = recipe else {
        return Ok(None);
    };
    let ingredients = conn.prepare_cached("SELECT i.food_id,f.name,i.grams,i.source_text,i.source_grams FROM recipe_ingredients i JOIN foods f ON f.id=i.food_id WHERE i.recipe_id=?1 AND i.deleted_at IS NULL ORDER BY i.position")?
        .query_map([&id], |row| stored_ingredient(conn, row))?.collect::<Result<Vec<_>>>()?;
    Ok(Some(RecipeDetail {
        name,
        cooked_grams,
        servings,
        ingredients,
        reference_url: conn.query_row(
            "SELECT reference_url FROM recipes WHERE id=?1",
            [&id],
            |row| row.get(0),
        )?,
        import_source: conn
            .query_row(
                "SELECT import_source FROM recipes WHERE id=?1",
                [&id],
                |row| row.get::<_, Option<String>>(0),
            )?
            .map(|json| {
                serde_json::from_str(&json).map_err(|error| {
                    Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
                })
            })
            .transpose()?,
        item_yield: conn.query_row(
            "SELECT item_label,item_count FROM recipes WHERE id=?1",
            [&id],
            |row| {
                let label: Option<String> = row.get(0)?;
                let count: Option<f64> = row.get(1)?;
                Ok(label
                    .zip(count)
                    .map(|(label, count)| ItemYield { label, count }))
            },
        )?,
        export_notes: conn.query_row(
            "SELECT export_notes FROM recipes WHERE id=?1",
            [&id],
            |row| row.get(0),
        )?,
        nutrition_basis: conn.query_row(
            "SELECT nutrition_basis FROM recipes WHERE id=?1",
            [id],
            |row| row.get(0),
        )?,
    }))
}

/// Reference-only edits do not change ingredients, nutrition or diary snapshots.
pub fn set_reference_url(
    conn: &Connection,
    user_id: &str,
    food_id: &str,
    url: Option<&str>,
) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE recipes SET reference_url=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
        WHERE user_id=?2 AND food_id=?3 AND deleted_at IS NULL
        AND EXISTS(SELECT 1 FROM foods WHERE id=?3 AND deleted_at IS NULL)",
        params![url, user_id, food_id],
    )? > 0)
}

/// A countable yield alongside the full serving (e.g. 12 tacos / 4 servings).
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ItemYield {
    pub label: String,
    pub count: f64,
}

fn recipe_portions(
    cooked_grams: f64,
    servings: f64,
    items: Option<&ItemYield>,
) -> Result<Vec<NewPortion>> {
    let bad = || Error::InvalidParameterName("recipe item yield".into());
    let grams = tracker_core::recipes::serving_grams(cooked_grams, servings).ok_or_else(bad)?;
    let mut portions = vec![NewPortion {
        name: "1 serving".into(),
        grams,
        is_label_serving: false,
    }];
    if let Some(items) = items {
        let label = items.label.trim();
        if label.is_empty()
            || label.eq_ignore_ascii_case("serving")
            || label.eq_ignore_ascii_case("g")
            || label.eq_ignore_ascii_case("oz")
            || label.eq_ignore_ascii_case("ml")
        {
            return Err(bad());
        }
        let grams =
            tracker_core::recipes::serving_grams(cooked_grams, items.count).ok_or_else(bad)?;
        portions.push(NewPortion {
            name: format!("1 {label}"),
            grams,
            is_label_serving: false,
        });
    }
    Ok(portions)
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecipeSource {
    Url { url: String },
    Photo { image: String },
}

/// Immutable source amounts, independent of the editable catalogue match.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct IngredientSource {
    pub text: String,
    pub grams: Option<f64>,
}

pub struct RecipeIngredient<'a> {
    pub food_id: &'a str,
    pub portion_id: &'a str,
    pub quantity: f64,
    pub source: Option<&'a IngredientSource>,
}

/// Cooked mass and serving count are required for a per-100g profile and
/// named "1 serving" portion. A transaction prevents partial recipes.
#[derive(Clone, Copy)]
pub struct RecipeInput<'a> {
    pub user_id: &'a str,
    pub name: &'a str,
    pub cooked_grams: f64,
    pub servings: f64,
    pub ingredients: &'a [RecipeIngredient<'a>],
    pub items: Option<&'a ItemYield>,
    pub source: Option<&'a RecipeSource>,
}

impl<'a> RecipeInput<'a> {
    pub fn new(
        user_id: &'a str,
        name: &'a str,
        cooked_grams: f64,
        servings: f64,
        ingredients: &'a [RecipeIngredient<'a>],
    ) -> Self {
        Self {
            user_id,
            name,
            cooked_grams,
            servings,
            ingredients,
            items: None,
            source: None,
        }
    }
}

pub fn create(conn: &mut Connection, input: &RecipeInput<'_>) -> Result<String> {
    let tx = conn.transaction()?;
    let food = create_in(&tx, input)?;
    tx.commit()?;
    Ok(food)
}

/// Transaction composition for atomic entry-only snapshots, not another public
/// creation policy. The caller retains ownership of its transaction.
pub(crate) fn create_in(tx: &Connection, input: &RecipeInput<'_>) -> Result<String> {
    let RecipeInput {
        user_id,
        name,
        cooked_grams,
        servings,
        ingredients,
        items,
        source,
    } = *input;
    let bad = || Error::InvalidParameterName("recipe yield or ingredient".into());
    let portions = recipe_portions(cooked_grams, servings, items)?;
    if ingredients.is_empty() || name.trim().is_empty() {
        return Err(bad());
    }
    let (nutrients, masses) = derive(tx, user_id, cooked_grams, ingredients)?;
    let food_id = foods::insert_food(
        tx,
        &NewFood {
            source: FoodSource::Recipe,
            source_id: None,
            name: name.into(),
            brand: None,
            aliases: None,
            nutrients,
            portions,
            barcodes: vec![],
        },
    )?
    .ok_or_else(bad)?;
    tx.execute(
        "UPDATE foods SET user_id = ?1 WHERE id = ?2",
        params![user_id, food_id],
    )?;
    let recipe_id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings)
        VALUES (?1,?2,?3,?4,?5)",
        params![recipe_id, user_id, food_id, cooked_grams, servings],
    )?;
    tx.execute(
        "UPDATE recipes SET item_label=?1,item_count=?2 WHERE id=?3",
        params![
            items.map(|i| i.label.trim()),
            items.map(|i| i.count),
            recipe_id
        ],
    )?;
    set_import_source(tx, &recipe_id, source)?;
    insert_ingredients(tx, &recipe_id, ingredients, &masses)?;
    Ok(food_id)
}

#[derive(Clone, Copy)]
pub enum MetadataUpdate {
    KeepExisting,
    /// Replace item yield and import source, including clearing with None.
    Replace,
}

pub struct RecipeUpdate<'a> {
    pub recipe: RecipeInput<'a>,
    pub food_id: &'a str,
    pub revise_history: bool,
    pub use_ingredient_nutrition: bool,
    pub metadata: MetadataUpdate,
}

impl<'a> RecipeUpdate<'a> {
    pub fn new(food_id: &'a str, recipe: RecipeInput<'a>) -> Self {
        Self {
            recipe,
            food_id,
            revise_history: false,
            use_ingredient_nutrition: false,
            metadata: MetadataUpdate::KeepExisting,
        }
    }
}

/// Workbook nutrition remains authoritative until explicitly switched. Saved
/// metadata reads stay outside the write transaction, matching the old wrapper.
pub fn update(conn: &mut Connection, input: &RecipeUpdate<'_>) -> Result<bool> {
    let RecipeInput {
        user_id,
        name,
        cooked_grams,
        servings,
        ingredients,
        items,
        source,
    } = input.recipe;
    let food_id = input.food_id;
    let revise_history = input.revise_history;
    let use_ingredient_nutrition = input.use_ingredient_nutrition;
    let detail = match input.metadata {
        MetadataUpdate::KeepExisting => get(conn, user_id, food_id)?,
        MetadataUpdate::Replace => None,
    };
    let (items, source) = match input.metadata {
        MetadataUpdate::KeepExisting => (
            detail
                .as_ref()
                .and_then(|recipe| recipe.item_yield.as_ref()),
            detail
                .as_ref()
                .and_then(|recipe| recipe.import_source.as_ref()),
        ),
        MetadataUpdate::Replace => (items, source),
    };
    let bad = || Error::InvalidParameterName("recipe yield or ingredient".into());
    let portions = recipe_portions(cooked_grams, servings, items)?;
    if name.trim().is_empty() || ingredients.is_empty() {
        return Err(bad());
    }
    let tx = conn.transaction()?;
    let recipe_id: Option<String> = {
        use rusqlite::OptionalExtension;
        tx.query_row(
            "SELECT id FROM recipes WHERE user_id=?1 AND food_id=?2 AND deleted_at IS NULL AND original_recipe_food_id IS NULL",
            params![user_id, food_id],
            |row| row.get(0),
        )
        .optional()?
    };
    let Some(recipe_id) = recipe_id else {
        return Ok(false);
    };
    let (mut nutrients, masses) = derive(&tx, user_id, cooked_grams, ingredients)?;
    let (basis, old_yield): (String, f64) = tx.query_row(
        "SELECT nutrition_basis,cooked_grams FROM recipes WHERE id=?1",
        [&recipe_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if basis == "exported" && !use_ingredient_nutrition {
        nutrients = foods::nutrients(&tx, food_id)?
            .into_iter()
            .filter_map(|(key, value)| {
                tracker_core::nutrients::by_key(&key)
                    .map(|n| (n.key, value * old_yield / cooked_grams))
            })
            .collect();
    }
    if use_ingredient_nutrition {
        tx.execute(
            "UPDATE recipes SET nutrition_basis='ingredients' WHERE id=?1",
            [&recipe_id],
        )?;
    }
    tx.execute(
        "UPDATE foods SET name=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2",
        params![name.trim(), food_id],
    )?;
    tx.execute("UPDATE recipes SET cooked_grams=?1,servings=?2,item_label=?4,item_count=?5,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?3", params![cooked_grams,servings,recipe_id,items.map(|i| i.label.trim()),items.map(|i| i.count)])?;
    set_import_source(&tx, &recipe_id, source)?;
    tx.execute("UPDATE recipe_ingredients SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE recipe_id=?1 AND deleted_at IS NULL", [&recipe_id])?;
    insert_ingredients(&tx, &recipe_id, ingredients, &masses)?;
    tx.execute("UPDATE portions SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE food_id=?1 AND deleted_at IS NULL", [food_id])?;
    foods::add_portions(&tx, food_id, &portions)?;
    tx.execute("DELETE FROM food_nutrients WHERE food_id=?1", [food_id])?;
    for (key, amount) in nutrients {
        foods::set_nutrient(&tx, food_id, key, amount)?;
    }
    if revise_history {
        foods::remap_logged_portions(&tx, user_id, food_id)?;
        foods::refresh_history(&tx, user_id, food_id)?;
    }
    crate::library::reviewed(&tx, user_id, food_id)?;
    tx.commit()?;
    Ok(true)
}

fn derive(
    conn: &Connection,
    user_id: &str,
    cooked_grams: f64,
    ingredients: &[RecipeIngredient<'_>],
) -> Result<(Vec<(&'static str, f64)>, Vec<f64>)> {
    let bad = || Error::InvalidParameterName("recipe ingredient".into());
    let mut profiles = Vec::new();
    let mut masses = Vec::new();
    for ingredient in ingredients {
        if !foods::available_to(conn, user_id, ingredient.food_id)? {
            return Err(bad());
        }
        let grams_per_portion =
            foods::grams_per_portion(conn, ingredient.food_id, ingredient.portion_id)?;
        let grams = tracker_core::portions::portion_grams(grams_per_portion, ingredient.quantity)
            .filter(|g| *g > 0.0)
            .ok_or_else(bad)?;
        let profile: NutrientProfile = foods::nutrients(conn, ingredient.food_id)?
            .into_iter()
            .collect();
        profiles.push(profile);
        masses.push(grams);
    }
    let sources: Vec<_> = profiles
        .iter()
        .zip(&masses)
        .map(|(profile, grams)| Ingredient {
            profile,
            grams: *grams,
        })
        .collect();
    let derived = tracker_core::recipes::derive_profile(&sources, cooked_grams).ok_or_else(bad)?;
    let nutrients: Vec<_> = derived
        .into_iter()
        .filter_map(|(key, amount)| {
            tracker_core::nutrients::by_key(&key).map(|nutrient| (nutrient.key, amount))
        })
        .collect();
    Ok((nutrients, masses))
}

fn set_import_source(
    conn: &Connection,
    recipe_id: &str,
    source: Option<&RecipeSource>,
) -> Result<()> {
    let json = source
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| Error::ToSqlConversionFailure(Box::new(error)))?;
    conn.execute(
        "UPDATE recipes SET import_source=?1 WHERE id=?2",
        params![json, recipe_id],
    )?;
    Ok(())
}

fn insert_ingredients(
    conn: &Connection,
    recipe_id: &str,
    ingredients: &[RecipeIngredient<'_>],
    masses: &[f64],
) -> Result<()> {
    for (position, (ingredient, grams)) in ingredients.iter().zip(masses).enumerate() {
        conn.execute(
            "INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position,source_text,source_grams)
            VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                Uuid::now_v7().to_string(),
                recipe_id,
                ingredient.food_id,
                grams,
                position,
                ingredient.source.map(|source| source.text.as_str()).unwrap_or(""),
                ingredient.source.and_then(|source| source.grams),
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn provenance_survives_saving_and_replacing_catalogue_foods() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let food = |name: &str| {
            foods::insert_food(
                &conn,
                &NewFood {
                    source: FoodSource::Custom,
                    source_id: None,
                    name: name.into(),
                    brand: None,
                    aliases: None,
                    nutrients: vec![("energy", 100.0)],
                    portions: vec![],
                    barcodes: vec![],
                },
            )
            .unwrap()
            .unwrap()
        };
        let original = food("Original match");
        let replacement = food("Replacement with different measures");
        let amount = IngredientSource {
            text: "2 cups flour (250 g)".into(),
            grams: Some(250.0),
        };
        let unweighed = IngredientSource {
            text: "1 tbsp oil".into(),
            grams: None,
        };
        for source in [
            RecipeSource::Url {
                url: "https://example.com/recipe".into(),
            },
            RecipeSource::Photo {
                image: "data:image/png;base64,iVBORw0KGgo=".into(),
            },
        ] {
            let ingredients = [
                RecipeIngredient {
                    food_id: &original,
                    portion_id: foods::GRAMS_1_ID,
                    quantity: 250.0,
                    source: Some(&amount),
                },
                RecipeIngredient {
                    food_id: &original,
                    portion_id: foods::GRAMS_1_ID,
                    quantity: 15.0,
                    source: Some(&unweighed),
                },
            ];
            let id = create(
                &mut conn,
                &RecipeInput {
                    items: None,
                    source: Some(&source),
                    ..RecipeInput::new("user", "Recipe", 265.0, 2.0, &ingredients)
                },
            )
            .unwrap();
            let detail = get(&conn, "user", &id).unwrap().unwrap();
            assert_eq!(
                serde_json::to_value(detail.import_source).unwrap(),
                serde_json::to_value(&source).unwrap()
            );
            assert_eq!(
                detail.ingredients[0].source.as_ref().unwrap().text,
                amount.text
            );
            assert_eq!(
                detail.ingredients[0].source.as_ref().unwrap().grams,
                Some(250.0)
            );
            assert_eq!(detail.ingredients[1].source.as_ref().unwrap().grams, None);
            assert!(
                !set_reference_url(&conn, "other", &id, Some("https://example.com/reference"))
                    .unwrap()
            );
            assert!(
                set_reference_url(&conn, "user", &id, Some("https://example.com/reference"))
                    .unwrap()
            );
            let changed = [RecipeIngredient {
                food_id: &replacement,
                portion_id: foods::GRAMS_1_ID,
                quantity: 300.0,
                source: Some(&amount),
            }];
            update(
                &mut conn,
                &RecipeUpdate {
                    revise_history: false,
                    use_ingredient_nutrition: false,
                    metadata: MetadataUpdate::Replace,
                    ..RecipeUpdate::new(
                        &id,
                        RecipeInput {
                            items: None,
                            source: Some(&source),
                            ..RecipeInput::new("user", "Recipe", 300.0, 2.0, &changed)
                        },
                    )
                },
            )
            .unwrap();
            let detail = get(&conn, "user", &id).unwrap().unwrap();
            assert_eq!(
                detail.reference_url.as_deref(),
                Some("https://example.com/reference")
            );
            assert_eq!(detail.ingredients[0].food_id, replacement);
            assert_eq!(detail.ingredients[0].grams, 300.0);
            assert_eq!(
                detail.ingredients[0].source.as_ref().unwrap().grams,
                Some(250.0)
            );
            assert_eq!(
                detail.ingredients[0].source.as_ref().unwrap().text,
                "2 cups flour (250 g)"
            );
            assert!(get(&conn, "other", &id).unwrap().is_none());
            set_reference_url(&conn, "user", &id, None).unwrap();
            assert!(
                get(&conn, "user", &id)
                    .unwrap()
                    .unwrap()
                    .reference_url
                    .is_none()
            );
        }
    }

    #[test]
    fn default_update_keeps_saved_yield_and_source_but_explicit_none_clears_them() {
        let mut conn = crate::test_support::memory(&["user"]);
        let food = crate::test_support::catalogue_food(&conn, "Filling", &[("energy", 200.0)]);
        let ingredients = [RecipeIngredient {
            food_id: &food,
            portion_id: foods::GRAMS_1_ID,
            quantity: 100.0,
            source: None,
        }];
        let items = ItemYield {
            label: "taco".into(),
            count: 12.0,
        };
        let source = RecipeSource::Url {
            url: "https://example.com/source".into(),
        };
        let id = create(
            &mut conn,
            &RecipeInput {
                items: Some(&items),
                source: Some(&source),
                ..RecipeInput::new("user", "Recipe", 100.0, 4.0, &ingredients)
            },
        )
        .unwrap();
        set_reference_url(&conn, "user", &id, Some("https://example.com/reference")).unwrap();
        update(
            &mut conn,
            &RecipeUpdate {
                revise_history: false,
                use_ingredient_nutrition: true,
                ..RecipeUpdate::new(
                    &id,
                    RecipeInput::new("user", "Revised", 120.0, 4.0, &ingredients),
                )
            },
        )
        .unwrap();
        let detail = get(&conn, "user", &id).unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(detail.item_yield).unwrap(),
            serde_json::to_value(&items).unwrap()
        );
        assert_eq!(
            serde_json::to_value(detail.import_source).unwrap(),
            serde_json::to_value(&source).unwrap()
        );
        assert_eq!(
            detail.reference_url.as_deref(),
            Some("https://example.com/reference")
        );
        update(
            &mut conn,
            &RecipeUpdate {
                revise_history: false,
                use_ingredient_nutrition: true,
                metadata: MetadataUpdate::Replace,
                ..RecipeUpdate::new(
                    &id,
                    RecipeInput {
                        items: None,
                        source: None,
                        ..RecipeInput::new("user", "Revised", 120.0, 4.0, &ingredients)
                    },
                )
            },
        )
        .unwrap();
        let detail = get(&conn, "user", &id).unwrap().unwrap();
        assert!(detail.item_yield.is_none());
        assert!(detail.import_source.is_none());
        assert_eq!(
            detail.reference_url.as_deref(),
            Some("https://example.com/reference")
        );
    }

    #[test]
    fn countable_yield_persists_and_logs_items_servings_and_grams() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let food = foods::insert_food(
            &conn,
            &NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Filling".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 200.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let ingredients = [RecipeIngredient {
            food_id: &food,
            portion_id: foods::GRAMS_1_ID,
            quantity: 1200.0,
            source: None,
        }];
        let items = ItemYield {
            label: "taco".into(),
            count: 12.0,
        };
        let recipe = create(
            &mut conn,
            &RecipeInput {
                items: Some(&items),
                source: None,
                ..RecipeInput::new("user", "Tacos", 1200.0, 4.0, &ingredients)
            },
        )
        .unwrap();
        let detail = get(&conn, "user", &recipe).unwrap().unwrap();
        assert_eq!(detail.item_yield.unwrap().count, 12.0);
        assert_eq!(detail.servings, 4.0);
        let portions = foods::portions(&conn, &recipe).unwrap();
        assert_eq!(portions[0].name, "1 serving");
        assert_eq!(portions[0].grams, 300.0);
        assert_eq!(portions[1].name, "1 taco");
        assert_eq!(portions[1].grams, 100.0);
        let mut entries = Vec::new();
        for (portion_id, quantity) in [
            (&portions[0].id[..], 1.0),
            (&portions[1].id[..], 3.0),
            (foods::GRAMS_1_ID, 300.0),
        ] {
            entries.push(
                crate::diary::add_entry(
                    &mut conn,
                    &crate::diary::NewEntry {
                        user_id: "user",
                        food_id: &recipe,
                        portion_id,
                        quantity,
                        eaten_at: "2026-01-01T12:00:00Z",
                        local_date: "2026-01-01",
                        time_zone: "UTC",
                    },
                )
                .unwrap(),
            );
        }
        let energy = |conn: &Connection, entry: &str| {
            conn.query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id=?1 AND nutrient_key='energy'",
                [entry],
                |row| row.get::<_, f64>(0),
            )
            .unwrap()
        };
        for entry in &entries {
            assert_eq!(energy(&conn, entry), 600.0);
        }
        // Editing preserves historical snapshots unless explicitly requested.
        update(
            &mut conn,
            &RecipeUpdate {
                revise_history: false,
                use_ingredient_nutrition: false,
                metadata: MetadataUpdate::Replace,
                ..RecipeUpdate::new(
                    &recipe,
                    RecipeInput {
                        items: Some(&items),
                        source: None,
                        ..RecipeInput::new("user", "Tacos", 600.0, 4.0, &ingredients)
                    },
                )
            },
        )
        .unwrap();
        for entry in &entries {
            assert_eq!(energy(&conn, entry), 600.0);
        }
        update(
            &mut conn,
            &RecipeUpdate {
                revise_history: true,
                use_ingredient_nutrition: false,
                metadata: MetadataUpdate::Replace,
                ..RecipeUpdate::new(
                    &recipe,
                    RecipeInput {
                        items: Some(&items),
                        source: None,
                        ..RecipeInput::new("user", "Tacos", 600.0, 4.0, &ingredients)
                    },
                )
            },
        )
        .unwrap();
        assert_eq!(energy(&conn, &entries[0]), 600.0);
        assert_eq!(energy(&conn, &entries[1]), 600.0);
        assert_eq!(energy(&conn, &entries[2]), 1200.0);
        assert!(
            create(
                &mut conn,
                &RecipeInput {
                    items: Some(&ItemYield {
                        label: "taco".into(),
                        count: 0.0
                    }),
                    source: None,
                    ..RecipeInput::new("user", "Bad", 1200.0, 4.0, &ingredients)
                }
            )
            .is_err()
        );
        assert!(
            recipe_portions(
                1200.0,
                4.0,
                Some(&ItemYield {
                    label: " ".into(),
                    count: 12.0
                })
            )
            .is_err()
        );
        update(
            &mut conn,
            &RecipeUpdate {
                revise_history: false,
                use_ingredient_nutrition: false,
                metadata: MetadataUpdate::Replace,
                ..RecipeUpdate::new(
                    &recipe,
                    RecipeInput {
                        items: None,
                        source: None,
                        ..RecipeInput::new("user", "Tacos", 600.0, 4.0, &ingredients)
                    },
                )
            },
        )
        .unwrap();
        assert!(
            get(&conn, "user", &recipe)
                .unwrap()
                .unwrap()
                .item_yield
                .is_none()
        );
        assert_eq!(foods::portions(&conn, &recipe).unwrap().len(), 1);
    }

    #[test]
    fn recipe_edits_keep_snapshots_unless_opted_in() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let ingredient = foods::insert_food(
            &conn,
            &NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Oats".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let items = [RecipeIngredient {
            food_id: &ingredient,
            portion_id: foods::GRAMS_1_ID,
            quantity: 100.0,
            source: None,
        }];
        let recipe = create(
            &mut conn,
            &RecipeInput::new("user", "Porridge", 100.0, 1.0, &items),
        )
        .unwrap();
        let serving = foods::portions(&conn, &recipe).unwrap()[0].id.clone();
        let entry = crate::diary::add_entry(
            &mut conn,
            &crate::diary::NewEntry {
                user_id: "user",
                food_id: &recipe,
                portion_id: &serving,
                quantity: 1.0,
                eaten_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
            },
        )
        .unwrap();
        let energy = |conn: &Connection| -> f64 {
            conn.query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id=?1 AND nutrient_key='energy'",
                [&entry],
                |row| row.get(0),
            )
            .unwrap()
        };
        let doubled = [RecipeIngredient {
            food_id: &ingredient,
            portion_id: foods::GRAMS_1_ID,
            quantity: 200.0,
            source: None,
        }];
        assert!(
            !update(
                &mut conn,
                &RecipeUpdate {
                    revise_history: true,
                    ..RecipeUpdate::new(
                        &recipe,
                        RecipeInput::new("other", "New", 100.0, 1.0, &doubled)
                    )
                }
            )
            .unwrap()
        );
        update(
            &mut conn,
            &RecipeUpdate {
                revise_history: false,
                ..RecipeUpdate::new(
                    &recipe,
                    RecipeInput::new("user", "Porridge", 100.0, 1.0, &doubled),
                )
            },
        )
        .unwrap();
        assert_eq!(energy(&conn), 100.0);
        update(
            &mut conn,
            &RecipeUpdate {
                revise_history: true,
                ..RecipeUpdate::new(
                    &recipe,
                    RecipeInput::new("user", "Porridge", 100.0, 1.0, &doubled),
                )
            },
        )
        .unwrap();
        assert_eq!(energy(&conn), 200.0);
        assert_eq!(
            get(&conn, "user", &recipe).unwrap().unwrap().ingredients[0].grams,
            200.0
        );
    }

    #[test]
    fn derives_and_persists_servings_without_inventing_missing_nutrients() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let ingredient = |name: &str, energy: f64, sodium: bool| NewFood {
            source: FoodSource::Custom,
            source_id: None,
            name: name.into(),
            brand: None,
            aliases: None,
            nutrients: if sodium {
                vec![("energy", energy), ("sodium", 50.0)]
            } else {
                vec![("energy", energy)]
            },
            portions: vec![NewPortion {
                name: "1 cup".into(),
                grams: 100.0,
                is_label_serving: false,
            }],
            barcodes: vec![],
        };
        let a = foods::insert_food(&conn, &ingredient("A", 200.0, true))
            .unwrap()
            .unwrap();
        let b = foods::insert_food(&conn, &ingredient("B", 100.0, false))
            .unwrap()
            .unwrap();
        let pa = foods::portions(&conn, &a).unwrap().remove(0).id;
        let pb = foods::portions(&conn, &b).unwrap().remove(0).id;
        let recipe = create(
            &mut conn,
            &RecipeInput::new(
                "user",
                "Soup",
                250.0,
                2.0,
                &[
                    RecipeIngredient {
                        food_id: &a,
                        portion_id: &pa,
                        quantity: 2.0,
                        source: None,
                    },
                    RecipeIngredient {
                        food_id: &b,
                        portion_id: &pb,
                        quantity: 1.0,
                        source: None,
                    },
                ],
            ),
        )
        .unwrap();
        assert_eq!(foods::portions(&conn, &recipe).unwrap()[0].grams, 125.0);
        assert_eq!(
            foods::nutrients(&conn, &recipe).unwrap(),
            vec![
                ("energy".into(), 200.0),
                ("fibre".into(), 0.0),
                ("sugars".into(), 0.0)
            ]
        );
        let count: i64 = conn
            .query_row("SELECT count(*) FROM recipe_ingredients", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 2);
        let grams_recipe = create(
            &mut conn,
            &RecipeInput::new(
                "user",
                "Plain",
                100.0,
                1.0,
                &[RecipeIngredient {
                    food_id: &a,
                    portion_id: foods::GRAMS_100_ID,
                    quantity: 1.0,
                    source: None,
                }],
            ),
        )
        .unwrap();
        assert_eq!(
            foods::nutrients(&conn, &grams_recipe).unwrap()[0],
            ("energy".into(), 200.0)
        );
        assert!(
            create(
                &mut conn,
                &RecipeInput::new(
                    "user",
                    "Bad",
                    250.0,
                    2.0,
                    &[RecipeIngredient {
                        food_id: &a,
                        portion_id: &pb,
                        quantity: 1.0,
                        source: None,
                    }]
                )
            )
            .is_err()
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM recipes", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
}
