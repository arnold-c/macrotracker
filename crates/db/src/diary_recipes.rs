//! Immutable recipe variants for one diary entry; Library recipes are untouched.

use crate::{foods, recipes};
use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use std::collections::HashSet;

#[derive(serde::Serialize)]
pub struct DiaryRecipe {
    pub original_food_id: String,
    pub modified: bool,
    /// Ingredient quantities are for this logged amount, not the whole batch.
    pub recipe: recipes::RecipeDetail,
}

#[derive(serde::Deserialize)]
pub struct IngredientChange {
    pub index: usize,
    pub grams: f64,
}

pub fn get(conn: &Connection, user: &str, entry: &str) -> Result<Option<DiaryRecipe>> {
    let row: Option<(String, f64, Option<String>)> = conn
        .query_row(
            "SELECT e.food_id,e.grams,r.original_recipe_food_id FROM log_entries e
         JOIN recipes r ON r.food_id=e.food_id AND r.user_id=e.user_id
         WHERE e.id=?1 AND e.user_id=?2 AND e.deleted_at IS NULL AND r.deleted_at IS NULL",
            params![entry, user],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((food, grams, original)) = row else {
        return Ok(None);
    };
    let Some(mut recipe) = recipes::get(conn, user, &food)? else {
        return Ok(None);
    };
    let scale = grams / recipe.cooked_grams;
    for item in &mut recipe.ingredients {
        item.grams *= scale;
        // Source amounts describe the imported batch, not the edited serving.
        item.source = None;
    }
    recipe.cooked_grams = grams;
    recipe.servings = 1.0;
    recipe.item_yield = None;
    Ok(Some(DiaryRecipe {
        modified: original.is_some(),
        original_food_id: original.unwrap_or(food),
        recipe,
    }))
}

/// Only existing ingredients can be changed/removed. A fresh hidden recipe
/// freezes the result, including when an earlier variant is already copied
/// or used as a nested ingredient. All changes commit together.
pub fn save(
    conn: &mut Connection,
    user: &str,
    entry: &str,
    changes: &[IngredientChange],
) -> Result<bool> {
    let bad = || Error::InvalidParameterName("one-time recipe ingredients".into());
    let tx = conn.transaction()?;
    let Some(detail) = get(&tx, user, entry)? else {
        return Ok(false);
    };
    if changes.is_empty() || changes.len() > 500 {
        return Err(bad());
    }
    let mut seen = HashSet::new();
    let old_mass: f64 = detail
        .recipe
        .ingredients
        .iter()
        .map(|item| item.grams)
        .sum();
    let new_mass: f64 = changes.iter().map(|item| item.grams).sum();
    let cooked = detail.recipe.cooked_grams * new_mass / old_mass;
    if !cooked.is_finite() || cooked <= 0.0 {
        return Err(bad());
    }
    let mut ingredients = Vec::new();
    for change in changes {
        let item = detail
            .recipe
            .ingredients
            .get(change.index)
            .ok_or_else(bad)?;
        if !seen.insert(change.index) || !change.grams.is_finite() || change.grams <= 0.0 {
            return Err(bad());
        }
        let allowed: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM foods WHERE id=?1 AND deleted_at IS NULL AND (user_id IS NULL OR user_id=?2))",
            params![item.food_id,user], |r| r.get(0))?;
        if !allowed {
            return Err(bad());
        }
        ingredients.push(recipes::RecipeIngredient {
            food_id: &item.food_id,
            portion_id: foods::GRAMS_1_ID,
            quantity: change.grams,
            source: None,
        });
    }
    let food = recipes::create_in(
        &tx,
        &recipes::RecipeInput {
            items: None,
            source: None,
            ..recipes::RecipeInput::new(user, &detail.recipe.name, cooked, 1.0, &ingredients)
        },
    )?;
    tx.execute("UPDATE foods SET library_hidden=1 WHERE id=?1", [&food])?;
    tx.execute(
        "UPDATE recipes SET original_recipe_food_id=?1 WHERE food_id=?2",
        params![detail.original_food_id, food],
    )?;
    tx.execute(
        "UPDATE log_entries SET food_id=?1,portion_id=NULL,quantity=?2,grams=?2,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?3 AND user_id=?4",
        params![food, cooked, entry, user],
    )?;
    tx.execute("DELETE FROM log_nutrients WHERE entry_id=?1", [entry])?;
    tx.execute(
        "INSERT INTO log_nutrients(entry_id,nutrient_key,amount)
        SELECT ?1,nutrient_key,amount_per_100g*?2/100.0 FROM food_nutrients WHERE food_id=?3",
        params![entry, cooked, food],
    )?;
    tx.commit()?;
    Ok(true)
}
