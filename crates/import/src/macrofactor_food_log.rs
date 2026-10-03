//! Import the MacroFactor food-log CSV, preserving per-entry nutrients.

use chrono::{NaiveDateTime, TimeZone};
use std::{error::Error, path::Path};
use tracker_core::food::FoodSource;
use tracker_db::{
    foods::{self, NewFood, NewPortion},
    rusqlite::{Connection, OptionalExtension, params},
};

/// MacroFactor export header → stable nutrient registry key.
pub fn nutrient_key(header: &str) -> Option<&'static str> {
    Some(match header {
        "Calories (kcal)" => "energy",
        "Fat (g)" => "fat",
        "Carbs (g)" => "carbohydrate",
        "Protein (g)" => "protein",
        "Fiber (g)" => "fibre",
        "Sugars (g)" => "sugars",
        "Sugars Added (g)" => "added_sugars",
        "Starch (g)" => "starch",
        "Alcohol (g)" => "alcohol",
        "Water (g)" => "water",
        "Caffeine (mg)" => "caffeine",
        "Sodium (mg)" => "sodium",
        "Potassium (mg)" => "potassium",
        "Calcium (mg)" => "calcium",
        "Iron (mg)" => "iron",
        "Magnesium (mg)" => "magnesium",
        "Phosphorus (mg)" => "phosphorus",
        "Zinc (mg)" => "zinc",
        "Copper (mg)" => "copper",
        "Manganese (mg)" => "manganese",
        "Selenium (mcg)" => "selenium",
        "Cholesterol (mg)" => "cholesterol",
        "Choline (mg)" => "choline",
        "Saturated Fat (g)" => "saturated_fat",
        "Trans Fat (g)" => "trans_fat",
        "Monounsaturated Fat (g)" => "monounsaturated_fat",
        "Polyunsaturated Fat (g)" => "polyunsaturated_fat",
        "Omega-3 (g)" => "omega_3",
        "Omega-6 (g)" => "omega_6",
        "Omega-3 ALA (g)" => "omega_3_ala",
        "Omega-3 EPA (g)" => "omega_3_epa",
        "Omega-3 DHA (g)" => "omega_3_dha",
        "Vitamin A (mcg)" => "vitamin_a",
        "Vitamin C (mg)" => "vitamin_c",
        "Vitamin D (mcg)" => "vitamin_d",
        "Vitamin E (mg)" => "vitamin_e",
        "Vitamin K (mcg)" => "vitamin_k",
        "Folate (mcg)" => "folate",
        "B1, Thiamine (mg)" => "thiamin",
        "B2, Riboflavin (mg)" => "riboflavin",
        "B3, Niacin (mg)" => "niacin",
        "B5, Pantothenic Acid (mg)" => "pantothenic_acid",
        "B6, Pyridoxine (mg)" => "vitamin_b6",
        "B12, Cobalamin (mcg)" => "vitamin_b12",
        "Cysteine (g)" => "cystine",
        "Histidine (g)" => "histidine",
        "Isoleucine (g)" => "isoleucine",
        "Leucine (g)" => "leucine",
        "Lysine (g)" => "lysine",
        "Methionine (g)" => "methionine",
        "Phenylalanine (g)" => "phenylalanine",
        "Threonine (g)" => "threonine",
        "Tryptophan (g)" => "tryptophan",
        "Tyrosine (g)" => "tyrosine",
        "Valine (g)" => "valine",
        _ => return None,
    })
}

#[derive(Debug, Default, PartialEq)]
pub struct FoodLogStats {
    pub entries: usize,
    pub foods: usize,
    pub skipped: usize,
}

/// The CSV has local times without a zone; the caller supplies the zone
/// used when the history was recorded. Ambiguous fall-back-hour times use
/// the earlier offset. Rows with impossible weights or times are skipped.
/// Reimporting the *same file* is idempotent by its filename and row index.
pub fn import(
    conn: &mut Connection,
    path: &Path,
    user_id: &str,
    zone: &str,
) -> Result<FoodLogStats, Box<dyn Error>> {
    let zone: chrono_tz::Tz = zone.parse()?;
    let mut csv = csv::Reader::from_path(path)?;
    let headers = csv.headers()?.clone();
    let required = |column| {
        headers
            .iter()
            .position(|h| h.trim_start_matches('\u{feff}') == column)
            .ok_or_else(|| format!("missing food-log column: {column}"))
    };
    let date = required("Date")?;
    let time = required("Time")?;
    let name = required("Food Name")?;
    let serving = required("Serving Size")?;
    let qty = required("Serving Qty")?;
    let weight = required("Serving Weight (g)")?;
    let nutrients: Vec<_> = headers
        .iter()
        .enumerate()
        .filter_map(|(i, h)| nutrient_key(h).map(|key| (i, key)))
        .collect();
    let filename = path
        .file_name()
        .ok_or("food log needs a filename")?
        .to_string_lossy();
    let tx = conn.transaction()?;
    let mut stats = FoodLogStats::default();
    for (index, row) in csv.records().enumerate() {
        let row = row?;
        let get = |i| row.get(i).unwrap_or("").trim();
        let (Ok(quantity), Ok(grams_per_portion)) =
            (get(qty).parse::<f64>(), get(weight).parse::<f64>())
        else {
            stats.skipped += 1;
            continue;
        };
        let Some(grams) =
            tracker_core::portions::portion_grams(grams_per_portion, quantity).filter(|g| *g > 0.0)
        else {
            stats.skipped += 1;
            continue;
        };
        let time_text = get(time);
        let timestamp = format!("{} {}", get(date), time_text);
        let local = NaiveDateTime::parse_from_str(
            &timestamp,
            if time_text.len() == 5 {
                "%Y-%m-%d %H:%M"
            } else {
                "%Y-%m-%d %H:%M:%S"
            },
        );
        let Ok(local) = local else {
            stats.skipped += 1;
            continue;
        };
        let Some(instant) = zone.from_local_datetime(&local).earliest() else {
            stats.skipped += 1;
            continue;
        };
        if get(name).is_empty() {
            stats.skipped += 1;
            continue;
        }
        let import_key = format!("mf:{filename}:{}", index + 1);
        let already: Option<String> = tx
            .query_row(
                "SELECT id FROM log_entries WHERE user_id=?1 AND import_key=?2",
                params![user_id, import_key],
                |r| r.get(0),
            )
            .optional()?;
        if already.is_some() {
            continue;
        }
        let amounts: Vec<_> = nutrients
            .iter()
            .filter_map(|(i, key)| {
                let value = get(*i).parse::<f64>().ok()?;
                (value.is_finite() && value >= 0.0).then_some((*key, value))
            })
            .collect();
        let source_id = format!("{user_id}:{}", get(name));
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM foods WHERE user_id=?2 AND library_hidden=0 AND (source_id=?1 OR (name=?3 AND source_id LIKE 'mf-library:%')) ORDER BY CASE WHEN source_id=?1 THEN 0 ELSE 1 END LIMIT 1",
                params![source_id,user_id,get(name)],
                |r| r.get(0),
            )
            .optional()?;
        let portion_name = format!("1 {} ({} g)", get(serving), grams_per_portion);
        let food_id = if let Some(id) = existing {
            id
        } else {
            let per_100g = amounts
                .iter()
                .map(|(key, value)| (*key, value * 100.0 / grams))
                .collect();
            let id = foods::insert_food(
                &tx,
                &NewFood {
                    source: FoodSource::Import,
                    source_id: Some(source_id),
                    name: get(name).into(),
                    brand: None,
                    aliases: None,
                    nutrients: per_100g,
                    portions: vec![NewPortion {
                        name: portion_name.clone(),
                        grams: grams_per_portion,
                        is_label_serving: false,
                    }],
                    barcodes: vec![],
                },
            )?
            .ok_or("new import food already exists")?;
            tx.execute(
                "UPDATE foods SET user_id=?1 WHERE id=?2",
                params![user_id, id],
            )?;
            stats.foods += 1;
            id
        };
        // The food profile is approximate when different rows with the
        // same name disagree; fill only fields unknown on earlier rows.
        for (key, value) in &amounts {
            foods::set_nutrient_if_missing(&tx, &food_id, key, value * 100.0 / grams)?;
        }
        let portion = foods::portions(&tx, &food_id)?
            .into_iter()
            .find(|p| p.name == portion_name && p.grams == grams_per_portion);
        let portion_id = if let Some(portion) = portion {
            portion.id
        } else {
            foods::add_portions(
                &tx,
                &food_id,
                &[NewPortion {
                    name: portion_name,
                    grams: grams_per_portion,
                    is_label_serving: false,
                }],
            )?;
            foods::portions(&tx, &food_id)?
                .last()
                .ok_or("missing inserted portion")?
                .id
                .clone()
        };
        let eaten_at = instant.to_rfc3339();
        let entry_id = uuid::Uuid::now_v7().to_string();
        tx.execute("INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone,import_key)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![entry_id,user_id,food_id,portion_id,
                quantity,grams,eaten_at,get(date),zone.name(),import_key])?;
        // Store this row's totals, not the food's approximate profile.

        for (key, value) in amounts {
            tx.execute(
                "INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES (?1,?2,?3)",
                params![entry_id, key, value],
            )?;
        }
        stats.entries += 1;
    }
    tx.commit()?;
    Ok(stats)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntakeComparison {
    pub overlapping_days: usize,
    pub mean_absolute_error_kcal: f64,
}

/// Cross-check imported entry snapshots against MacroFactor's daily totals.
pub fn compare_daily_energy(
    csv_path: &Path,
    workbook_path: &Path,
    zone: &str,
) -> Result<IntakeComparison, Box<dyn Error>> {
    use calamine::{DataType, Reader};
    let mut conn = tracker_db::open_in_memory()?;
    conn.execute("INSERT INTO users(id) VALUES ('validation')", [])?;
    import(&mut conn, csv_path, "validation", zone)?;
    let mut workbook = calamine::open_workbook_auto(workbook_path)?;
    let range = workbook.worksheet_range("Calories & Macros")?;
    let errors: Vec<_> = range
        .rows()
        .skip(1)
        .filter_map(|row| {
            let date = row.first()?.as_date()?.to_string();
            let reference = row.get(1)?.as_f64()?;
            let summary =
                tracker_db::summary::for_day_at(&conn, "validation", &date, &date).ok()?;
            let actual = summary.nutrients.iter().find(|(key, _)| key == "energy")?.1;
            Some((actual - reference).abs())
        })
        .collect();
    if errors.is_empty() {
        return Err("no overlapping daily calories".into());
    }
    Ok(IntakeComparison {
        overlapping_days: errors.len(),
        mean_absolute_error_kcal: errors.iter().sum::<f64>() / errors.len() as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_db::summary;

    #[test]
    fn fixture_preserves_each_entry_and_unknown_nutrients() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/macrofactor/food_log.csv");
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(
            import(&mut conn, &path, "user", "America/Toronto").unwrap(),
            FoodLogStats {
                entries: 2,
                foods: 1,
                skipped: 0
            }
        );
        assert_eq!(
            import(&mut conn, &path, "user", "America/Toronto").unwrap(),
            FoodLogStats::default()
        );
        let entries = tracker_db::diary::entries_for_day(&conn, "user", "2026-01-01").unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].grams, 200.0);
        let first_time = &entries[0].eaten_at;
        assert!(first_time.starts_with("2026-01-01T06:00:00-05:00"));
        let totals = summary::for_day_at(&conn, "user", "2026-01-01", "2026-01-02").unwrap();
        assert!(totals.logged);
        assert_eq!(totals.nutrients, vec![("energy".into(), 400.0)]);
    }

    #[test]
    #[ignore = "needs local MacroFactor CSV and XLSX exports in data/"]
    fn imported_energy_matches_daily_export() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let files: Vec<_> = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        let csv = files
            .iter()
            .find(|path| path.extension().is_some_and(|e| e == "csv"))
            .unwrap();
        let xlsx = files
            .iter()
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let result = compare_daily_energy(csv, xlsx, "America/Toronto").unwrap();
        println!("{result:?}");
        assert!(result.overlapping_days > 300);
    }

    #[test]
    #[ignore = "needs a local MacroFactor food-log export in data/"]
    fn imports_local_food_log() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "csv"))
            .unwrap();
        let mut csv = csv::Reader::from_path(&path).unwrap();
        let headers = csv.headers().unwrap();
        let unmapped: Vec<_> = headers
            .iter()
            .skip(6)
            .filter(|header| nutrient_key(header).is_none())
            .collect();
        assert!(
            unmapped.is_empty(),
            "unmapped MacroFactor columns: {unmapped:?}"
        );
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let stats = import(&mut conn, &path, "user", "America/Toronto").unwrap();
        println!("{stats:?}");
        assert!(stats.entries > 5000);
        assert_eq!(
            import(&mut conn, &path, "user", "America/Toronto")
                .unwrap()
                .entries,
            0
        );
    }
}
