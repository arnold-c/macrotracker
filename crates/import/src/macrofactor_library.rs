//! Workbook library export: review missing masses instead of guessing them.
use calamine::{Data, DataType, Reader, open_workbook_auto};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
use tracker_core::food::FoodSource;
use tracker_db::{foods::{self, NewFood, NewPortion}, rusqlite::{Connection, params}};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryRow {
    pub name: String,
    pub recipe: bool,
    pub grams: Option<f64>,
    pub servings: f64,
    pub serving: String,
    pub notes: String,
    pub nutrients: BTreeMap<String, f64>,
}

pub fn parse(path: &Path) -> Result<Vec<LibraryRow>, crate::Error> {
    let mut workbook = open_workbook_auto(path)?;
    let mut result = Vec::new();
    for (sheet, recipe) in [("Custom Foods", false), ("Recipes", true)] {
        if !workbook.sheet_names().iter().any(|name| name == sheet) { continue; }
        let range = workbook.worksheet_range(sheet)?;
        let mut rows = range.rows();
        let headers: Vec<_> = rows.next().ok_or("Missing library headers")?.iter().map(ToString::to_string).collect();
        for row in rows {
            result.push(parse_row(&headers, row, recipe)?);
        }
    }
    Ok(result)
}

fn parse_row(headers: &[String], row: &[Data], recipe: bool) -> Result<LibraryRow, crate::Error> {
    let cell = |name: &str| headers.iter().position(|header| header == name).and_then(|i| row.get(i));
    let text = |name: &str| cell(name).map(ToString::to_string).unwrap_or_default();
    let number = |name: &str| cell(name).and_then(|value| value.as_f64());
    let name = text(if recipe { "Recipe Name" } else { "Food Name" });
    if name.trim().is_empty() { return Err("Missing library food name".into()); }
    let nutrients = headers.iter().zip(row).filter_map(|(header, value)| {
        let key = super::macrofactor_food_log::nutrient_key(header)?;
        let value = value.as_f64()?;
        Some((key.to_owned(), value))
    }).collect();
    let notes = if recipe {
        headers.iter().zip(row).filter(|(header, _)| matches!(header.as_str(), "Ingredients" | "Description" | "Preparation Time (min)" | "Cooking Time (min)") || header.starts_with("Step "))
            .filter(|(_, value)| !value.to_string().is_empty())
            .map(|(header, value)| format!("{header}: {value}")).collect::<Vec<_>>().join("\n")
    } else { String::new() };
    Ok(LibraryRow { name, recipe, grams: number(if recipe { "Total Weight (g)" } else { "Serving Weight (g)" }),
        servings: number("Serving Qty").unwrap_or(1.0), serving: text("Serving Size"), notes, nutrients })
}

pub fn validate(rows: &[LibraryRow]) -> Result<(), crate::Error> {
    if rows.len() > 20_000 { return Err("Too many library rows".into()); }
    for row in rows {
        if row.name.trim().is_empty() || !row.grams.is_some_and(|g| g.is_finite() && g > 0.0)
            || !row.servings.is_finite() || row.servings <= 0.0 || row.nutrients.is_empty()
            || row.nutrients.iter().any(|(key, value)| !value.is_finite() || *value < 0.0 || tracker_core::nutrients::by_key(key).is_none()) {
            return Err(format!("{}: enter a positive mass and quantity, and valid nutrients, or remove the row", row.name).into());
        }
    }
    Ok(())
}

pub fn save(conn: &mut Connection, user_id: &str, rows: &[LibraryRow]) -> Result<usize, crate::Error> {
    validate(rows)?;
    let tx = conn.transaction()?;
    let mut added = 0;
    for row in rows {
        let source_id = format!("mf-library:{user_id}:{}:{}", row.recipe, row.name);
        let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM foods WHERE source_id=?1)", [&source_id], |r| r.get(0))?;
        if exists { continue; }
        let grams = row.grams.unwrap();
        let nutrients = row.nutrients.iter().map(|(key, value)| {
            let key = tracker_core::nutrients::by_key(key).unwrap().key;
            (key, value * 100.0 / grams)
        }).collect();
        let food_id = foods::insert_food(&tx, &NewFood { source: if row.recipe { FoodSource::Recipe } else { FoodSource::Custom },
            source_id: Some(source_id), name: row.name.clone(), brand: None, aliases: None, nutrients,
            portions: vec![NewPortion { name: if row.recipe { "1 serving".into() } else { format!("{} {}", row.servings, if row.serving.is_empty() { "serving" } else { &row.serving }) },
                grams: if row.recipe { grams / row.servings } else { grams }, is_label_serving: !row.recipe }], barcodes: vec![] })?.ok_or("Duplicate library food")?;
        tx.execute("UPDATE foods SET user_id=?1 WHERE id=?2", params![user_id, food_id])?;
        if row.recipe {
            // Exported ingredient text has no stable food IDs or nutrient profiles.
            // Preserve it as notes; use a single explicit nutrient snapshot ingredient.
            let snapshot = foods::insert_food(&tx, &NewFood { source: FoodSource::Import, source_id: None,
                name: format!("Exported nutrient snapshot: {}", row.name), brand: None, aliases: None,
                nutrients: foods::nutrients(&tx, &food_id)?.into_iter().map(|(key, value)| (tracker_core::nutrients::by_key(&key).unwrap().key, value)).collect(), portions: vec![], barcodes: vec![] })?.ok_or("Snapshot food")?;
            tx.execute("UPDATE foods SET user_id=?1 WHERE id=?2", params![user_id, snapshot])?;
            tx.execute("INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings,export_notes) VALUES (?1,?2,?1,?3,?4,?5)", params![food_id,user_id,grams,row.servings,row.notes])?;
            tx.execute("INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES (?1,?1,?2,?3,0)", params![food_id,snapshot,grams])?;
        }
        added += 1;
    }
    tx.commit()?;
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_export_columns_without_guessing_missing_mass() {
        let headers = ["Recipe Name", "Total Weight (g)", "Serving Qty", "Calories (kcal)", "Ingredients", "Step 1"].map(String::from);
        let row = [Data::String("Soup".into()), Data::Empty, Data::Float(4.0), Data::Float(800.0), Data::String("Beans (1 cup)".into()), Data::String("Simmer".into())];
        let parsed = parse_row(&headers, &row, true).unwrap();
        assert_eq!(parsed.grams, None);
        assert_eq!(parsed.nutrients["energy"], 800.0);
        assert!(parsed.notes.contains("Simmer"));
        assert!(validate(&[parsed]).is_err());
    }
    #[test]
    fn imports_library_with_portions_notes_and_idempotent_identity() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", []).unwrap();
        let rows = vec![LibraryRow { name: "Soup".into(), recipe: true, grams: Some(800.0), servings: 4.0,
            serving: String::new(), notes: "Ingredients: Beans\nStep 1: Simmer".into(),
            nutrients: BTreeMap::from([("energy".into(), 800.0), ("protein".into(), 40.0)]) },
            LibraryRow { name: "Bread".into(), recipe: false, grams: Some(60.0), servings: 2.0,
            serving: "slice".into(), notes: String::new(), nutrients: BTreeMap::from([("energy".into(), 150.0)]) }];
        assert_eq!(save(&mut conn, "user", &rows).unwrap(), 2);
        assert_eq!(save(&mut conn, "user", &rows).unwrap(), 0);
        let recipe = tracker_db::recipes::list(&conn, "user").unwrap().remove(0);
        let detail = tracker_db::recipes::get(&conn, "user", &recipe.id).unwrap().unwrap();
        assert_eq!(detail.cooked_grams, 800.0);
        assert_eq!(detail.servings, 4.0);
        assert!(detail.export_notes.contains("Simmer"));
        assert_eq!(foods::nutrients(&conn, &recipe.id).unwrap()[0].1, 100.0);
        let mut invalid = rows.clone(); invalid[1].grams = None;
        assert!(save(&mut conn, "user", &invalid).is_err());
    }
    #[test]
    #[ignore = "needs local workbook"]
    fn parses_local_workbook_library() {
        let rows = parse(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/MacroFactor-20260928113347.xlsx")).unwrap();
        assert_eq!(rows.iter().filter(|row| row.recipe).count(), 44);
        assert_eq!(rows.iter().filter(|row| !row.recipe).count(), 100);
    }
}
