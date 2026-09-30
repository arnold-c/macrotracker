//! Persist a recipe as a food with derived nutrients and a serving.

use crate::foods::{self, NewFood, NewPortion};
use rusqlite::{Connection, Error, Result, params};
use tracker_core::{food::FoodSource, portions::NutrientProfile, recipes::Ingredient};
use uuid::Uuid;

pub fn list(conn: &Connection, user_id: &str) -> Result<Vec<foods::FoodSummary>> {
    conn.prepare_cached("SELECT f.id,f.name,f.brand,f.source FROM recipes r JOIN foods f ON f.id=r.food_id WHERE r.user_id=?1 AND r.deleted_at IS NULL AND f.deleted_at IS NULL ORDER BY f.name")?
        .query_map([user_id], |row| Ok(foods::FoodSummary { id: row.get(0)?, name: row.get(1)?, brand: row.get(2)?, source: row.get(3)? }))?.collect()
}

#[derive(serde::Serialize)]
pub struct RecipeDetail {
    pub name: String,
    pub cooked_grams: f64,
    pub servings: f64,
    pub ingredients: Vec<StoredIngredient>,
    pub export_notes: String,
    pub nutrition_basis: String,
}

#[derive(serde::Serialize)]
pub struct StoredIngredient {
    pub food_id: String,
    pub name: String,
    pub grams: f64,
}

pub fn get(conn: &Connection, user_id: &str, food_id: &str) -> Result<Option<RecipeDetail>> {
    use rusqlite::OptionalExtension;
    let recipe = conn.query_row("SELECT r.id,f.name,r.cooked_grams,r.servings FROM recipes r JOIN foods f ON f.id=r.food_id WHERE r.user_id=?1 AND r.food_id=?2 AND r.deleted_at IS NULL AND f.deleted_at IS NULL",
        params![user_id,food_id], |row| Ok((row.get::<_,String>(0)?, row.get(1)?, row.get(2)?, row.get(3)?))).optional()?;
    let Some((id, name, cooked_grams, servings)) = recipe else {
        return Ok(None);
    };
    let ingredients = conn.prepare_cached("SELECT i.food_id,f.name,i.grams FROM recipe_ingredients i JOIN foods f ON f.id=i.food_id WHERE i.recipe_id=?1 AND i.deleted_at IS NULL ORDER BY i.position")?
        .query_map([&id], |row| Ok(StoredIngredient { food_id: row.get(0)?, name: row.get(1)?, grams: row.get(2)? }))?.collect::<Result<Vec<_>>>()?;
    Ok(Some(RecipeDetail {
        name,
        cooked_grams,
        servings,
        ingredients,
        export_notes: conn.query_row("SELECT export_notes FROM recipes WHERE id=?1", [&id], |row| row.get(0))?,
        nutrition_basis: conn.query_row("SELECT nutrition_basis FROM recipes WHERE id=?1", [id], |row| row.get(0))?,
    }))
}

pub struct RecipeIngredient<'a> {
    pub food_id: &'a str,
    pub portion_id: &'a str,
    pub quantity: f64,
}

/// Cooked mass and serving count are required for a per-100g profile and
/// named "1 serving" portion. A transaction prevents partial recipes.
pub fn create(
    conn: &mut Connection,
    user_id: &str,
    name: &str,
    cooked_grams: f64,
    servings: f64,
    ingredients: &[RecipeIngredient<'_>],
) -> Result<String> {
    let bad = || Error::InvalidParameterName("recipe yield or ingredient".into());
    let serving_grams =
        tracker_core::recipes::serving_grams(cooked_grams, servings).ok_or_else(bad)?;
    if ingredients.is_empty() || name.trim().is_empty() {
        return Err(bad());
    }
    let tx = conn.transaction()?;
    let (nutrients, masses) = derive(&tx, cooked_grams, ingredients)?;
    let food_id = foods::insert_food(
        &tx,
        &NewFood {
            source: FoodSource::Recipe,
            source_id: None,
            name: name.into(),
            brand: None,
            aliases: None,
            nutrients,
            portions: vec![NewPortion {
                name: "1 serving".into(),
                grams: serving_grams,
                is_label_serving: false,
            }],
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
    insert_ingredients(&tx, &recipe_id, ingredients, &masses)?;
    tx.commit()?;
    Ok(food_id)
}

pub fn update(
    conn: &mut Connection,
    user_id: &str,
    food_id: &str,
    name: &str,
    cooked_grams: f64,
    servings: f64,
    ingredients: &[RecipeIngredient<'_>],
    revise_history: bool,
) -> Result<bool> {
    update_with_basis(conn,user_id,food_id,name,cooked_grams,servings,ingredients,revise_history,false)
}

/// Workbook exports keep their known nutrition until the user opts into derivation.
pub fn update_with_basis(
    conn: &mut Connection, user_id: &str, food_id: &str, name: &str,
    cooked_grams: f64, servings: f64, ingredients: &[RecipeIngredient<'_>],
    revise_history: bool, use_ingredient_nutrition: bool,
) -> Result<bool> {
    let bad = || Error::InvalidParameterName("recipe yield or ingredient".into());
    let serving_grams =
        tracker_core::recipes::serving_grams(cooked_grams, servings).ok_or_else(bad)?;
    if name.trim().is_empty() || ingredients.is_empty() {
        return Err(bad());
    }
    let tx = conn.transaction()?;
    let recipe_id: Option<String> = {
        use rusqlite::OptionalExtension;
        tx.query_row(
            "SELECT id FROM recipes WHERE user_id=?1 AND food_id=?2 AND deleted_at IS NULL",
            params![user_id, food_id],
            |row| row.get(0),
        )
        .optional()?
    };
    let Some(recipe_id) = recipe_id else {
        return Ok(false);
    };
    let (mut nutrients, masses) = derive(&tx, cooked_grams, ingredients)?;
    let (basis, old_yield): (String,f64) = tx.query_row("SELECT nutrition_basis,cooked_grams FROM recipes WHERE id=?1", [&recipe_id], |r| Ok((r.get(0)?,r.get(1)?)))?;
    if basis == "exported" && !use_ingredient_nutrition {
        nutrients = foods::nutrients(&tx,food_id)?.into_iter().filter_map(|(key,value)|
            tracker_core::nutrients::by_key(&key).map(|n| (n.key,value * old_yield / cooked_grams))).collect();
    }
    if use_ingredient_nutrition { tx.execute("UPDATE recipes SET nutrition_basis='ingredients' WHERE id=?1", [&recipe_id])?; }
    tx.execute(
        "UPDATE foods SET name=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2",
        params![name.trim(), food_id],
    )?;
    tx.execute("UPDATE recipes SET cooked_grams=?1,servings=?2,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?3", params![cooked_grams,servings,recipe_id])?;
    tx.execute("UPDATE recipe_ingredients SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE recipe_id=?1 AND deleted_at IS NULL", [&recipe_id])?;
    insert_ingredients(&tx, &recipe_id, ingredients, &masses)?;
    tx.execute("UPDATE portions SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE food_id=?1 AND deleted_at IS NULL", [food_id])?;
    foods::add_portions(
        &tx,
        food_id,
        &[NewPortion {
            name: "1 serving".into(),
            grams: serving_grams,
            is_label_serving: false,
        }],
    )?;
    tx.execute("DELETE FROM food_nutrients WHERE food_id=?1", [food_id])?;
    for (key, amount) in nutrients {
        foods::set_nutrient(&tx, food_id, key, amount)?;
    }
    if revise_history {
        foods::remap_logged_portions(&tx, user_id, food_id)?;
        foods::refresh_history(&tx, user_id, food_id)?;
    }
    crate::library::reviewed(&tx,user_id,food_id)?;
    tx.commit()?;
    Ok(true)
}

fn derive(
    conn: &Connection,
    cooked_grams: f64,
    ingredients: &[RecipeIngredient<'_>],
) -> Result<(Vec<(&'static str, f64)>, Vec<f64>)> {
    let bad = || Error::InvalidParameterName("recipe ingredient".into());
    let mut profiles = Vec::new();
    let mut masses = Vec::new();
    for ingredient in ingredients {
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

fn insert_ingredients(
    conn: &Connection,
    recipe_id: &str,
    ingredients: &[RecipeIngredient<'_>],
    masses: &[f64],
) -> Result<()> {
    for (position, (ingredient, grams)) in ingredients.iter().zip(masses).enumerate() {
        conn.execute(
            "INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position)
            VALUES (?1,?2,?3,?4,?5)",
            params![
                Uuid::now_v7().to_string(),
                recipe_id,
                ingredient.food_id,
                grams,
                position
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
        }];
        let recipe = create(&mut conn, "user", "Porridge", 100.0, 1.0, &items).unwrap();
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
        }];
        assert!(
            !update(
                &mut conn, "other", &recipe, "New", 100.0, 1.0, &doubled, true
            )
            .unwrap()
        );
        update(
            &mut conn, "user", &recipe, "Porridge", 100.0, 1.0, &doubled, false,
        )
        .unwrap();
        assert_eq!(energy(&conn), 100.0);
        update(
            &mut conn, "user", &recipe, "Porridge", 100.0, 1.0, &doubled, true,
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
            "user",
            "Soup",
            250.0,
            2.0,
            &[
                RecipeIngredient {
                    food_id: &a,
                    portion_id: &pa,
                    quantity: 2.0,
                },
                RecipeIngredient {
                    food_id: &b,
                    portion_id: &pb,
                    quantity: 1.0,
                },
            ],
        )
        .unwrap();
        assert_eq!(foods::portions(&conn, &recipe).unwrap()[0].grams, 125.0);
        assert_eq!(
            foods::nutrients(&conn, &recipe).unwrap(),
            vec![("energy".into(), 200.0)]
        );
        let count: i64 = conn
            .query_row("SELECT count(*) FROM recipe_ingredients", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 2);
        let grams_recipe = create(
            &mut conn,
            "user",
            "Plain",
            100.0,
            1.0,
            &[RecipeIngredient {
                food_id: &a,
                portion_id: foods::GRAMS_100_ID,
                quantity: 1.0,
            }],
        )
        .unwrap();
        assert_eq!(
            foods::nutrients(&conn, &grams_recipe).unwrap()[0],
            ("energy".into(), 200.0)
        );
        assert!(
            create(
                &mut conn,
                "user",
                "Bad",
                250.0,
                2.0,
                &[RecipeIngredient {
                    food_id: &a,
                    portion_id: &pb,
                    quantity: 1.0
                }]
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
