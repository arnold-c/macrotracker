//! Workbook library export: review missing masses instead of guessing them.
use calamine::{Data, DataType, Reader};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tracker_core::food::FoodSource;
use tracker_db::{
    foods::{self, NewFood, NewPortion},
    rusqlite::{Connection, params},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryRow {
    pub name: String,
    pub recipe: bool,
    pub grams: Option<f64>,
    pub servings: f64,
    pub serving: String,
    pub notes: String,
    #[serde(default)]
    pub ingredients: String,
    pub nutrients: BTreeMap<String, f64>,
}

pub fn parse<RS: std::io::Read + std::io::Seek>(
    workbook: &mut calamine::Sheets<RS>,
) -> Result<Vec<LibraryRow>, crate::Error> {
    let mut result = Vec::new();
    for (sheet, recipe) in [("Custom Foods", false), ("Recipes", true)] {
        if !workbook.sheet_names().iter().any(|name| name == sheet) {
            continue;
        }
        let range = workbook.worksheet_range(sheet)?;
        let mut rows = range.rows();
        let headers: Vec<_> = rows
            .next()
            .ok_or("Missing library headers")?
            .iter()
            .map(ToString::to_string)
            .collect();
        for row in rows {
            if row.iter().all(|cell| matches!(cell, Data::Empty)) {
                continue;
            }
            result.push(parse_row(&headers, row, recipe)?);
        }
    }
    Ok(result)
}

fn parse_row(headers: &[String], row: &[Data], recipe: bool) -> Result<LibraryRow, crate::Error> {
    let cell = |name: &str| {
        headers
            .iter()
            .position(|header| header == name)
            .and_then(|i| row.get(i))
    };
    let text = |name: &str| cell(name).map(ToString::to_string).unwrap_or_default();
    let number = |name: &str| cell(name).and_then(|value| value.as_f64());
    let name = text(if recipe { "Recipe Name" } else { "Food Name" });
    let nutrients = headers
        .iter()
        .zip(row)
        .filter_map(|(header, value)| {
            let key = super::macrofactor_food_log::nutrient_key(header)?;
            let value = value.as_f64()?;
            Some((key.to_owned(), value))
        })
        .collect();
    // Instructions, descriptions and times are deliberately not imported; only
    // the ingredient text is kept, as input for ingredient reconstruction.
    let notes = if recipe {
        let ingredients = text("Ingredients");
        if ingredients.trim().is_empty() {
            String::new()
        } else {
            format!("Ingredients: {ingredients}")
        }
    } else {
        String::new()
    };
    Ok(LibraryRow {
        name,
        recipe,
        grams: number(if recipe {
            "Total Weight (g)"
        } else {
            "Serving Weight (g)"
        }),
        servings: number("Serving Qty").unwrap_or(1.0),
        serving: text("Serving Size"),
        notes,
        ingredients: text("Ingredients"),
        nutrients,
    })
}

pub fn validate(rows: &[LibraryRow]) -> Result<(), crate::Error> {
    if rows.len() > 20_000 {
        return Err("Too many library rows".into());
    }
    for row in rows {
        if row.name.trim().is_empty()
            || !row.grams.is_some_and(|g| g.is_finite() && g > 0.0)
            || !row.servings.is_finite()
            || row.servings <= 0.0
            || row.nutrients.is_empty()
            || row.nutrients.iter().any(|(key, value)| {
                !value.is_finite() || *value < 0.0 || tracker_core::nutrients::by_key(key).is_none()
            })
        {
            return Err(format!(
                "{}: enter a positive mass and quantity, and valid nutrients, or remove the row",
                row.name
            )
            .into());
        }
    }
    Ok(())
}

/// Invalid or ambiguous rows are retained in staging, not dropped or guessed.
/// Re-import preserves completed edits and repairs uniquely named legacy foods.
pub fn save(
    conn: &mut Connection,
    user_id: &str,
    rows: &[LibraryRow],
) -> Result<usize, crate::Error> {
    if rows.len() > 20_000 {
        return Err("Too many library rows".into());
    }
    let tx = conn.transaction()?;
    let mut added = 0;
    for (index, row) in rows.iter().enumerate() {
        let category = if row.recipe { "recipe" } else { "custom" };
        let staging_name = if row.name.trim().is_empty() {
            format!("Unnamed {category} row {}", index + 1)
        } else {
            row.name.clone()
        };
        let identity = format!("mf-library:{user_id}:{}:{}", row.recipe, row.name);
        let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM library_imports WHERE user_id=?1 AND category=?2 AND name=?3 AND (food_id IS NOT NULL OR state <> 'needs_review'))", params![user_id,category,staging_name], |r| r.get(0))?;
        if exists {
            continue;
        }
        let deleted: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM foods WHERE user_id=?1 AND (lower(trim(name))=lower(trim(?2)) OR source_id=?3) AND source IN ('import','custom','recipe') AND deleted_at IS NOT NULL)", params![user_id,row.name,identity], |r| r.get(0))?;
        if deleted {
            continue;
        }
        let payload = serde_json::to_string(row)?;
        let error = validate(std::slice::from_ref(row))
            .err()
            .map(|e| e.to_string());
        let candidates = {
            let mut stmt = tx.prepare("SELECT id,source FROM foods WHERE user_id=?1 AND (lower(trim(name))=lower(trim(?2)) OR source_id=?3) AND source IN ('import','custom','recipe') AND library_hidden=0 AND deleted_at IS NULL")?;
            stmt.query_map(params![user_id, row.name, identity], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?
        };
        let error = error.or_else(|| (candidates.len() > 1).then(|| "Multiple foods have this name. Rename or delete duplicates in Library, then retry.".into()));
        // Never overwrite an independently created custom food or recipe by name.
        let owned_identity: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM foods WHERE user_id=?1 AND source_id=?2)",
            params![user_id, identity],
            |r| r.get(0),
        )?;
        let error = error.or_else(|| candidates.first().filter(|(_,source)| source != "import" && !owned_identity)
            .map(|_| "A manually created food already has this name. Rename it or the import before retrying.".into()));
        let food_id = if error.is_none() {
            Some(save_row(
                &tx,
                user_id,
                row,
                candidates.first().map(|(id, _)| id.as_str()),
                &identity,
            )?)
        } else {
            None
        };
        let reconstruct = if row.recipe {
            food_id
                .as_ref()
                .map(|id| {
                    tx.query_row(
                        "SELECT nutrition_basis='exported' FROM recipes WHERE food_id=?1",
                        [id],
                        |r| r.get::<_, bool>(0),
                    )
                })
                .transpose()?
                .unwrap_or(false)
        } else {
            false
        };
        tx.execute("INSERT INTO library_imports(id,user_id,food_id,category,name,payload,state,error) VALUES (?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(user_id,category,name) DO UPDATE SET food_id=excluded.food_id,payload=excluded.payload,state=excluded.state,error=excluded.error,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            params![uuid::Uuid::now_v7().to_string(),user_id,food_id,category,staging_name,payload,
                if error.is_some() { "needs_review" } else if reconstruct { "pending" } else { "ready" },error.unwrap_or_default()])?;
        added += usize::from(food_id.is_some());
    }
    tx.commit()?;
    Ok(added)
}

fn save_row(
    conn: &Connection,
    user: &str,
    row: &LibraryRow,
    existing: Option<&str>,
    identity: &str,
) -> Result<String, crate::Error> {
    let grams = row.grams.ok_or("Missing mass")?;
    let nutrients: Vec<_> = row
        .nutrients
        .iter()
        .map(|(key, value)| {
            (
                tracker_core::nutrients::by_key(key).unwrap().key,
                value * 100.0 / grams,
            )
        })
        .collect();
    let portions = vec![NewPortion {
        name: if row.recipe {
            "1 serving".into()
        } else {
            format!(
                "{} {}",
                row.servings,
                if row.serving.is_empty() {
                    "serving"
                } else {
                    &row.serving
                }
            )
        },
        grams: if row.recipe {
            grams / row.servings
        } else {
            grams
        },
        is_label_serving: !row.recipe,
    }];
    let source = if row.recipe {
        FoodSource::Recipe
    } else {
        FoodSource::Custom
    };
    if let Some(id) = existing {
        let already_canonical: bool = conn.query_row(
            "SELECT source <> 'import' FROM foods WHERE id=?1",
            [id],
            |r| r.get(0),
        )?;
        let has_recipe: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM recipes WHERE food_id=?1)",
            [id],
            |r| r.get(0),
        )?;
        if already_canonical && (!row.recipe || has_recipe) {
            return Ok(id.to_owned());
        }
    }
    let id = if let Some(id) = existing {
        // Keep the ID, old portions and diary snapshots intact while promoting it.
        conn.execute("UPDATE foods SET source=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2", params![if row.recipe { "recipe" } else { "custom" },id])?;
        conn.execute("DELETE FROM food_nutrients WHERE food_id=?1", [id])?;
        for (key, value) in &nutrients {
            foods::set_nutrient(conn, id, key, *value)?;
        }
        foods::add_portions(conn, id, &portions)?;
        id.to_owned()
    } else {
        let id = foods::insert_food(
            conn,
            &NewFood {
                source,
                source_id: Some(identity.into()),
                name: row.name.clone(),
                brand: None,
                aliases: None,
                nutrients: nutrients.clone(),
                portions,
                barcodes: vec![],
            },
        )?
        .ok_or("Duplicate library food")?;
        conn.execute("UPDATE foods SET user_id=?1 WHERE id=?2", params![user, id])?;
        id
    };
    if row.recipe {
        let has_recipe: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM recipes WHERE food_id=?1)",
            [&id],
            |r| r.get(0),
        )?;
        if !has_recipe {
            let snapshot = foods::insert_food(
                conn,
                &NewFood {
                    source: FoodSource::Import,
                    source_id: None,
                    name: format!("Exported nutrient snapshot: {}", row.name),
                    brand: None,
                    aliases: None,
                    nutrients,
                    portions: vec![],
                    barcodes: vec![],
                },
            )?
            .ok_or("Snapshot food")?;
            conn.execute(
                "UPDATE foods SET user_id=?1,library_hidden=1 WHERE id=?2",
                params![user, snapshot],
            )?;
            conn.execute("INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings,export_notes,nutrition_basis) VALUES (?1,?2,?1,?3,?4,?5,'exported')", params![id,user,grams,row.servings,row.notes])?;
            conn.execute("INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES (?1,?1,?2,?3,0)", params![id,snapshot,grams])?;
        }
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn parses_export_columns_without_guessing_missing_mass() {
        let headers = [
            "Recipe Name",
            "Total Weight (g)",
            "Serving Qty",
            "Calories (kcal)",
            "Ingredients",
            "Step 1",
        ]
        .map(String::from);
        let row = [
            Data::String("Soup".into()),
            Data::Empty,
            Data::Float(4.0),
            Data::Float(800.0),
            Data::String("Beans (1 cup)".into()),
            Data::String("Simmer".into()),
        ];
        let parsed = parse_row(&headers, &row, true).unwrap();
        assert_eq!(parsed.grams, None);
        assert_eq!(parsed.nutrients["energy"], 800.0);
        assert!(!parsed.notes.contains("Simmer"));
        assert_eq!(parsed.notes, "Ingredients: Beans (1 cup)");
        assert!(validate(&[parsed]).is_err());
    }
    #[test]
    fn imports_library_with_portions_notes_and_idempotent_identity() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let rows = vec![
            LibraryRow {
                name: "Soup".into(),
                recipe: true,
                grams: Some(800.0),
                servings: 4.0,
                serving: String::new(),
                notes: "Ingredients: Beans\nStep 1: Simmer".into(),
                ingredients: "Beans".into(),
                nutrients: BTreeMap::from([("energy".into(), 800.0), ("protein".into(), 40.0)]),
            },
            LibraryRow {
                name: "Bread".into(),
                recipe: false,
                grams: Some(60.0),
                servings: 2.0,
                serving: "slice".into(),
                notes: String::new(),
                ingredients: String::new(),
                nutrients: BTreeMap::from([("energy".into(), 150.0)]),
            },
        ];
        assert_eq!(save(&mut conn, "user", &rows).unwrap(), 2);
        assert_eq!(save(&mut conn, "user", &rows).unwrap(), 0);
        let recipe = tracker_db::recipes::list(&conn, "user").unwrap().remove(0);
        let detail = tracker_db::recipes::get(&conn, "user", &recipe.id)
            .unwrap()
            .unwrap();
        assert_eq!(detail.cooked_grams, 800.0);
        assert_eq!(detail.servings, 4.0);
        assert!(detail.export_notes.contains("Simmer"));
        assert_eq!(foods::nutrients(&conn, &recipe.id).unwrap()[0].1, 100.0);
        // The Library endpoints must expose imported items to their normal editors.
        let custom = tracker_db::custom_foods::list(&conn, "user").unwrap();
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0].name, "Bread");
        assert!(
            tracker_db::custom_foods::list(&conn, "other")
                .unwrap()
                .is_empty()
        );
        assert!(
            tracker_db::recipes::list(&conn, "other")
                .unwrap()
                .is_empty()
        );
        let portions = foods::portions(&conn, &custom[0].id).unwrap();
        assert!(
            tracker_db::custom_foods::update(
                &mut conn,
                "user",
                &custom[0].id,
                &tracker_db::custom_foods::CustomFood {
                    name: "Edited bread",
                    brand: None,
                    nutrients: &[("energy", 300.0)],
                    portions: &[NewPortion {
                        name: portions[0].name.clone(),
                        grams: portions[0].grams,
                        is_label_serving: true,
                    }],
                    barcodes: &[]
                },
                false
            )
            .unwrap()
        );
        assert_eq!(
            tracker_db::custom_foods::list(&conn, "user").unwrap()[0].name,
            "Edited bread"
        );
        let ingredients = detail
            .ingredients
            .iter()
            .map(|ingredient| tracker_db::recipes::RecipeIngredient {
                food_id: &ingredient.food_id,
                portion_id: foods::GRAMS_1_ID,
                quantity: ingredient.grams,
                source: ingredient.source.as_ref(),
            })
            .collect::<Vec<_>>();
        assert!(
            tracker_db::recipes::update(
                &mut conn,
                &tracker_db::recipes::RecipeUpdate {
                    revise_history: false,
                    ..tracker_db::recipes::RecipeUpdate::new(
                        &recipe.id,
                        tracker_db::recipes::RecipeInput::new(
                            "user",
                            "Edited soup",
                            detail.cooked_grams,
                            detail.servings,
                            &ingredients
                        )
                    )
                }
            )
            .unwrap()
        );
        let edited = tracker_db::recipes::get(&conn, "user", &recipe.id)
            .unwrap()
            .unwrap();
        assert_eq!(edited.name, "Edited soup");
        assert_eq!(edited.export_notes, detail.export_notes);
        assert_eq!(foods::nutrients(&conn, &recipe.id).unwrap()[0].1, 100.0);
        let mut invalid = rows.clone();
        invalid[1].grams = None;
        assert_eq!(save(&mut conn, "user", &invalid).unwrap(), 0);
    }
    fn library_row(name: &str, recipe: bool) -> LibraryRow {
        LibraryRow {
            name: name.into(),
            recipe,
            grams: Some(200.0),
            servings: 2.0,
            serving: "slice".into(),
            notes: "Ingredients: 200 g beans\nStep 1: Simmer".into(),
            ingredients: "200 g beans".into(),
            nutrients: BTreeMap::from([("energy".into(), 400.0)]),
        }
    }

    #[test]
    fn repairs_legacy_names_in_place_without_changing_diary_snapshots() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,user_id,source,source_id,name) VALUES ('soup','user','import','user:Soup','Soup'),('bread','user','import','user:Bread','Bread'),('other','other','import','other:Soup','Soup');
            INSERT INTO portions(id,food_id,name,grams) VALUES ('old','soup','1 bowl',150);
            INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone) VALUES ('entry','user','soup','old',1,150,'2026-01-01T12:00:00Z','2026-01-01','UTC');
            INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',123);").unwrap();
        let rows = [library_row("Soup", true), library_row("Bread", false)];
        assert_eq!(save(&mut conn, "user", &rows).unwrap(), 2);
        assert_eq!(save(&mut conn, "user", &rows).unwrap(), 0);
        assert_eq!(
            tracker_db::recipes::list(&conn, "user").unwrap()[0].id,
            "soup"
        );
        assert_eq!(
            tracker_db::custom_foods::list(&conn, "user").unwrap()[0].id,
            "bread"
        );
        assert_eq!(tracker_db::library::foods(&conn, "user").unwrap().len(), 2);
        assert_eq!(
            tracker_db::library::imports(&conn, "user").unwrap()[0].state,
            "pending"
        );
        let history: (String,String,f64) = conn.query_row("SELECT food_id,portion_id,n.amount FROM log_entries e JOIN log_nutrients n ON n.entry_id=e.id WHERE e.id='entry'",[],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!(history, ("soup".into(), "old".into(), 123.0));
        assert_eq!(
            conn.query_row("SELECT source FROM foods WHERE id='other'", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "import"
        );
        assert!(tracker_db::library::delete(&mut conn, "user", "soup").unwrap());
        assert_eq!(save(&mut conn, "user", &rows).unwrap(), 0);
        assert_eq!(
            conn.query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id='entry'",
                [],
                |r| r.get::<_, f64>(0)
            )
            .unwrap(),
            123.0
        );
    }

    #[test]
    fn reimport_does_not_replace_preexisting_canonical_edits() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let mut row = library_row("Bread", false);
        save(&mut conn, "user", &[row.clone()]).unwrap();
        let food = tracker_db::custom_foods::list(&conn, "user")
            .unwrap()
            .remove(0);
        foods::set_nutrient(&conn, &food.id, "energy", 999.0).unwrap();
        conn.execute(
            "UPDATE foods SET name='Renamed bread' WHERE id=?1",
            [&food.id],
        )
        .unwrap();
        // Simulate a library imported/edited before the durable queue existed.
        conn.execute("DELETE FROM library_imports", []).unwrap();
        row.nutrients.insert("energy".into(), 100.0);
        save(&mut conn, "user", &[row]).unwrap();
        assert_eq!(foods::nutrients(&conn, &food.id).unwrap()[0].1, 999.0);
        assert_eq!(
            tracker_db::custom_foods::list(&conn, "user").unwrap()[0].name,
            "Renamed bread"
        );
    }

    #[test]
    fn unnamed_rows_are_retained_independently_in_staging() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let row = library_row("", false);
        assert_eq!(save(&mut conn, "user", &[row.clone(), row]).unwrap(), 0);
        let items = tracker_db::library::imports(&conn, "user").unwrap();
        assert_eq!(items.len(), 2);
        assert!(
            items
                .iter()
                .all(|item| item.state == "needs_review" && item.food_id.is_none())
        );
    }

    #[test]
    fn stages_bad_masses_and_ambiguous_names_then_accepts_corrections() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user');
            INSERT INTO foods(id,user_id,source,name) VALUES ('a','user','import','Soup'),('b','user','import','Soup');").unwrap();
        let mut bread = library_row("Bread", false);
        bread.grams = None;
        let soup = library_row("Soup", true);
        assert_eq!(
            save(&mut conn, "user", &[bread.clone(), soup.clone()]).unwrap(),
            0
        );
        let staged = tracker_db::library::imports(&conn, "user").unwrap();
        assert_eq!(staged.len(), 2);
        assert!(
            staged
                .iter()
                .all(|item| item.state == "needs_review" && item.food_id.is_none())
        );
        bread.grams = Some(60.0);
        assert_eq!(save(&mut conn, "user", &[bread]).unwrap(), 1);
        assert_eq!(
            tracker_db::library::imports(&conn, "user").unwrap().len(),
            1
        );
        conn.execute("UPDATE foods SET name='Different soup' WHERE id='b'", [])
            .unwrap();
        assert_eq!(save(&mut conn, "user", &[soup]).unwrap(), 1);
        assert_eq!(tracker_db::recipes::list(&conn, "user").unwrap()[0].id, "a");
    }

    #[test]
    #[ignore = "needs local workbook"]
    fn parses_local_workbook_library() {
        let rows = parse(
            &mut calamine::open_workbook_auto(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../data/MacroFactor-20260928113347.xlsx"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(rows.iter().filter(|row| row.recipe).count(), 44);
        assert_eq!(rows.iter().filter(|row| !row.recipe).count(), 100);
    }
}
