//! Persist a recipe as a food with derived nutrients and a serving.

use crate::foods::{self, NewFood, NewPortion};
use rusqlite::{Connection, Error, Result, params};
use tracker_core::{food::FoodSource, portions::NutrientProfile, recipes::Ingredient};
use uuid::Uuid;

pub fn list(conn: &Connection, user_id: &str) -> Result<Vec<foods::FoodSummary>> {
    conn.prepare_cached("SELECT f.id,f.name,f.brand,f.source FROM recipes r JOIN foods f ON f.id=r.food_id WHERE r.user_id=?1 AND r.deleted_at IS NULL AND f.deleted_at IS NULL ORDER BY f.name")?
        .query_map([user_id], |row| Ok(foods::FoodSummary { id: row.get(0)?, name: row.get(1)?, brand: row.get(2)?, source: row.get(3)? }))?.collect()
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
    let mut profiles = Vec::new();
    let mut masses = Vec::new();
    for ingredient in ingredients {
        let grams_per_portion =
            foods::grams_per_portion(&tx, ingredient.food_id, ingredient.portion_id)?;
        let grams = tracker_core::portions::portion_grams(grams_per_portion, ingredient.quantity)
            .filter(|g| *g > 0.0)
            .ok_or_else(bad)?;
        let profile: NutrientProfile = foods::nutrients(&tx, ingredient.food_id)?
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
    for (position, (ingredient, grams)) in ingredients.iter().zip(masses).enumerate() {
        tx.execute(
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
    tx.commit()?;
    Ok(food_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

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
