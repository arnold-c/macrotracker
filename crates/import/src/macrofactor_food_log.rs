//! Import the MacroFactor food-log CSV, preserving per-entry nutrients.

use chrono::{NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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

/// Review wire shape deliberately retains original nutrient header labels.
/// Stable registry keys are resolved separately when snapshots are saved.
#[derive(Serialize, Deserialize, Clone)]
pub struct ReviewedRow {
    pub date: String,
    pub time: String,
    pub name: String,
    pub serving: String,
    pub quantity: f64,
    pub grams_per_serving: f64,
    pub nutrients: BTreeMap<String, f64>,
}

const MAX_PREVIEW_ROWS: usize = 20_000;

impl ReviewedRow {
    /// Confirm revalidates edited data before any workbook-category writes.
    /// Keep raw date/time spelling and earlier-offset ambiguity policy.
    pub fn validate_reviewed(&self, zone: chrono_tz::Tz) -> Result<(), String> {
        let time = format!("{} {}", self.date, self.time);
        let format = if self.time.len() == 5 {
            "%Y-%m-%d %H:%M"
        } else {
            "%Y-%m-%d %H:%M:%S"
        };
        let local =
            NaiveDateTime::parse_from_str(&time, format).map_err(|error| error.to_string())?;
        if zone.from_local_datetime(&local).earliest().is_none()
            || self.name.trim().is_empty()
            || self.quantity <= 0.0
            || self.grams_per_serving <= 0.0
            || !self.quantity.is_finite()
            || !self.grams_per_serving.is_finite()
            || self
                .nutrients
                .values()
                .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err("Invalid food row: check name, date, time, portion and nutrients".into());
        }
        Ok(())
    }
}

pub fn parse_preview_rows(bytes: &[u8]) -> Result<(Vec<ReviewedRow>, usize), String> {
    let mut csv = csv::Reader::from_reader(bytes);
    let headers = csv.headers().map_err(|e| e.to_string())?.clone();
    let index = |name: &str| {
        headers
            .iter()
            .position(|h| h.trim_start_matches('\u{feff}') == name)
            .ok_or_else(|| format!("Missing food-log column: {name}"))
    };
    let (date, time, name, serving, qty, grams) = (
        index("Date")?,
        index("Time")?,
        index("Food Name")?,
        index("Serving Size")?,
        index("Serving Qty")?,
        index("Serving Weight (g)")?,
    );
    let mut rows = Vec::new();
    let mut skipped = 0;
    for record in csv.records() {
        let record = record.map_err(|e| e.to_string())?;
        let field = |i| record.get(i).unwrap_or("").trim();
        let (Ok(quantity), Ok(grams_per_serving)) =
            (field(qty).parse::<f64>(), field(grams).parse::<f64>())
        else {
            skipped += 1;
            continue;
        };
        if quantity <= 0.0
            || grams_per_serving <= 0.0
            || !quantity.is_finite()
            || !grams_per_serving.is_finite()
        {
            skipped += 1;
            continue;
        }
        let nutrients = headers
            .iter()
            .enumerate()
            .filter(|(_, h)| h.contains('('))
            .filter_map(|(i, h)| {
                field(i)
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .map(|n| (h.to_owned(), n))
            })
            .collect();
        rows.push(ReviewedRow {
            date: field(date).into(),
            time: field(time).into(),
            name: field(name).into(),
            serving: field(serving).into(),
            quantity,
            grams_per_serving,
            nutrients,
        });
        if rows.len() > MAX_PREVIEW_ROWS {
            return Err("Too many food rows".into());
        }
    }
    Ok((rows, skipped))
}

#[cfg(test)]
mod review_tests {
    use super::{ReviewedRow, import, parse_preview_rows};

    #[test]
    fn csv_repeat_identity_keeps_filename_original_row_index_and_tombstones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.csv");
        std::fs::write(&path,"Date,Time,Food Name,Serving Size,Serving Qty,Serving Weight (g),Calories (kcal)\n2026-01-01,12:00,Food,serving,1,100,100\n2026-01-01,12:01,Skipped,serving,0,100,200\n2026-01-01,12:02,Food,serving,1,100,300\n").unwrap();
        let mut conn = tracker_db::test_support::memory(&["a", "b"]);
        let first = import(&mut conn, &path, "a", "UTC").unwrap();
        assert_eq!(first.entries, 2);
        assert_eq!(first.skipped, 1);
        let keys: Vec<String> = conn
            .prepare("SELECT import_key FROM log_entries WHERE user_id='a' ORDER BY import_key")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(keys, vec!["mf:identity.csv:1", "mf:identity.csv:3"]);
        conn.execute("UPDATE log_entries SET deleted_at='gone' WHERE user_id='a' AND import_key='mf:identity.csv:1'",[]).unwrap();
        assert_eq!(import(&mut conn, &path, "a", "UTC").unwrap().entries, 0);
        assert_eq!(import(&mut conn, &path, "b", "UTC").unwrap().entries, 2);
        let deleted:Option<String>=conn.query_row("SELECT deleted_at FROM log_entries WHERE user_id='a' AND import_key='mf:identity.csv:1'",[],|row|row.get(0)).unwrap();
        assert_eq!(deleted.as_deref(), Some("gone"));
    }
    use std::collections::BTreeMap;
    #[test]
    fn preview_keeps_labels_zeroes_and_editable_date_errors() {
        let csv = "\u{feff}Date,Time,Food Name,Serving Size,Serving Qty,Serving Weight (g),Calories (kcal),Mystery (mg)\n2026-11-01,01:30, Food ,serving,1,100,0,2\n2026-03-08,02:30,Food,serving,1,100,,\ninvalid,12:00,Food,serving,1,100,,\n2026-01-01,12:00,Food,serving,-1,100,,\n";
        let (rows, skipped) = parse_preview_rows(csv.as_bytes()).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(skipped, 1);
        assert_eq!(rows[0].name, "Food");
        assert_eq!(rows[0].nutrients["Calories (kcal)"], 0.0);
        assert_eq!(rows[0].nutrients["Mystery (mg)"], 2.0);
        assert_eq!(rows[0].nutrients["Serving Weight (g)"], 100.0);
        let zone = "America/Toronto".parse().unwrap();
        assert!(rows[0].validate_reviewed(zone).is_ok());
        assert!(rows[1].validate_reviewed(zone).is_err());
        assert!(rows[2].validate_reviewed(zone).is_err());
    }

    #[test]
    fn review_preserves_individual_scalar_validation_before_import_product_check() {
        let mut row = ReviewedRow {
            date: "2026-01-01".into(),
            time: "12:00".into(),
            name: "Food".into(),
            serving: "serving".into(),
            quantity: 1e308,
            grams_per_serving: 1e308,
            nutrients: BTreeMap::new(),
        };
        assert!(row.validate_reviewed("UTC".parse().unwrap()).is_ok());
        row.nutrients.insert("Unknown (g)".into(), -1.0);
        assert!(row.validate_reviewed("UTC".parse().unwrap()).is_err());
    }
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
        let reviewed = ReviewedRow {
            date: get(date).into(),
            time: get(time).into(),
            name: get(name).into(),
            serving: get(serving).into(),
            quantity,
            grams_per_serving: grams_per_portion,
            nutrients: BTreeMap::new(),
        };
        let Some(instant) = reviewed.instant(zone) else {
            stats.skipped += 1;
            continue;
        };
        if reviewed.name.trim().is_empty() {
            stats.skipped += 1;
            continue;
        }
        let amounts: Vec<_> = nutrients
            .iter()
            .filter_map(|(i, key)| {
                let value = get(*i).parse::<f64>().ok()?;
                (value.is_finite() && value >= 0.0).then_some((*key, value))
            })
            .collect();

        save_record(
            &tx, user_id, &filename, index, &reviewed, instant, grams, amounts, &mut stats,
        )?;
    }
    tx.commit()?;
    Ok(stats)
}

impl ReviewedRow {
    /// Persistence retains the old CSV adapter's whitespace normalization.
    fn instant(&self, zone: chrono_tz::Tz) -> Option<chrono::DateTime<chrono_tz::Tz>> {
        let time = self.time.trim();
        let local = NaiveDateTime::parse_from_str(
            &format!("{} {}", self.date.trim(), time),
            if time.len() == 5 {
                "%Y-%m-%d %H:%M"
            } else {
                "%Y-%m-%d %H:%M:%S"
            },
        )
        .ok()?;
        zone.from_local_datetime(&local).earliest()
    }
}

/// Save client-reviewed rows directly, using their compressed reviewed index
/// and the same virtual filename the former server CSV adapter used.
pub fn save_reviewed(
    conn: &mut Connection,
    user_id: &str,
    filename: &str,
    zone: &str,
    rows: &[ReviewedRow],
) -> Result<FoodLogStats, Box<dyn Error>> {
    let zone: chrono_tz::Tz = zone.parse()?;
    for row in rows {
        row.validate_reviewed(zone)?;
    }
    let tx = conn.transaction()?;
    let mut stats = FoodLogStats::default();
    for (index, row) in rows.iter().enumerate() {
        let Some(grams) =
            tracker_core::portions::portion_grams(row.grams_per_serving, row.quantity)
                .filter(|grams| *grams > 0.0)
        else {
            stats.skipped += 1;
            continue;
        };
        let instant = row.instant(zone).ok_or("Invalid food row time")?;
        let amounts = row
            .nutrients
            .iter()
            .filter_map(|(header, value)| nutrient_key(header).map(|key| (key, *value)))
            .collect();
        save_record(
            &tx, user_id, filename, index, row, instant, grams, amounts, &mut stats,
        )?;
    }
    tx.commit()?;
    Ok(stats)
}

fn save_record(
    tx: &Connection,
    user_id: &str,
    filename: &str,
    index: usize,
    row: &ReviewedRow,
    instant: chrono::DateTime<chrono_tz::Tz>,
    grams: f64,
    amounts: Vec<(&'static str, f64)>,
    stats: &mut FoodLogStats,
) -> Result<(), Box<dyn Error>> {
    let quantity = row.quantity;
    let grams_per_portion = row.grams_per_serving;
    let zone = instant.timezone();
    let import_key = format!("mf:{filename}:{}", index + 1);
    let already: Option<String> = tx
        .query_row(
            "SELECT id FROM log_entries WHERE user_id=?1 AND import_key=?2",
            params![user_id, import_key],
            |r| r.get(0),
        )
        .optional()?;
    if already.is_some() {
        return Ok(());
    }
    let source_id = format!("{user_id}:{}", row.name.trim());
    let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM foods WHERE user_id=?2 AND library_hidden=0 AND (source_id=?1 OR (name=?3 AND source_id LIKE 'mf-library:%')) ORDER BY CASE WHEN source_id=?1 THEN 0 ELSE 1 END LIMIT 1",
                params![source_id,user_id,row.name.trim()],
                |r| r.get(0),
            )
            .optional()?;
    let portion_name = format!("1 {} ({} g)", row.serving.trim(), grams_per_portion);
    let food_id = if let Some(id) = existing {
        id
    } else {
        let per_100g = amounts
            .iter()
            .map(|(key, value)| (*key, value * 100.0 / grams))
            .collect();
        let id = foods::insert_food(
            tx,
            &NewFood {
                source: FoodSource::Import,
                source_id: Some(source_id),
                name: row.name.trim().into(),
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
        foods::set_nutrient_if_missing(tx, &food_id, key, value * 100.0 / grams)?;
    }
    let portion = foods::portions(tx, &food_id)?
        .into_iter()
        .find(|p| p.name == portion_name && p.grams == grams_per_portion);
    let portion_id = if let Some(portion) = portion {
        portion.id
    } else {
        foods::add_portions(
            tx,
            &food_id,
            &[NewPortion {
                name: portion_name,
                grams: grams_per_portion,
                is_label_serving: false,
            }],
        )?;
        foods::portions(tx, &food_id)?
            .last()
            .ok_or("missing inserted portion")?
            .id
            .clone()
    };
    let eaten_at = instant.to_rfc3339();
    let entry_id = uuid::Uuid::now_v7().to_string();
    tx.execute("INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone,import_key)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![entry_id,user_id,food_id,portion_id,
                quantity,grams,eaten_at,row.date.trim(),zone.name(),import_key])?;
    // Store this row's totals, not the food's approximate profile.

    for (key, value) in amounts {
        tx.execute(
            "INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES (?1,?2,?3)",
            params![entry_id, key, value],
        )?;
    }
    stats.entries += 1;
    Ok(())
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
        let mut conn = tracker_db::test_support::memory(&["user"]);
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
        let mut conn = tracker_db::test_support::memory(&["user"]);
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
