//! Canadian Nutrient File (Health Canada, Open Government Licence).
//!
//! Reads the CSVs from the 2026 "All Resource Data" zip, extracted into
//! one directory: `food_name.csv`, `nutrient_amount.csv`,
//! `measure_name.csv` and `measure_weight_conversion.csv`.
//! Nutrient amounts are per 100 g of edible portion. Measures of type 6
//! ("user-defined") are household portions whose conversion value is
//! the portion's weight in grams.

use crate::{Error, ImportStats};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use tracker_core::food::FoodSource;
use tracker_core::{nutrients, portions};
use tracker_db::foods::{NewFood, NewPortion, insert_food};
use tracker_db::rusqlite::Connection;

const HOUSEHOLD_MEASURE: u32 = 6;

#[derive(Deserialize)]
struct FoodRow {
    #[serde(rename = "Food_Code")]
    code: u32,
    #[serde(rename = "Food_Description_EN")]
    name_en: String,
    #[serde(rename = "Food_Description_FR")]
    name_fr: String,
    #[serde(rename = "Alternate_Description_EN")]
    alternate_en: String,
    #[serde(rename = "Alternate_Description_FR")]
    alternate_fr: String,
}

#[derive(Deserialize)]
struct NutrientAmountRow {
    #[serde(rename = "Food_Code")]
    food: u32,
    #[serde(rename = "Nutrient_Code")]
    nutrient: u16,
    #[serde(rename = "Nutrient_Amount")]
    amount: f64,
}

#[derive(Deserialize)]
struct MeasureNameRow {
    #[serde(rename = "Measure_Code")]
    code: u32,
    #[serde(rename = "Measure_Description_and_Unit_EN")]
    name: String,
}

#[derive(Deserialize)]
struct MeasureWeightRow {
    #[serde(rename = "Food_Code")]
    food: u32,
    #[serde(rename = "Measure_Type_Code")]
    kind: u32,
    #[serde(rename = "Measure_Code")]
    measure: u32,
    #[serde(rename = "Measure_Weight_Conversion")]
    grams: f64,
}

/// Finds `file` in `dir` ignoring case: the official zip uses
/// `Food_Name.csv`, the per-file downloads use `food_name.csv`.
fn find(dir: &Path, file: &str) -> Result<std::path::PathBuf, Error> {
    std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(file))
        })
        .ok_or_else(|| format!("{file} not found in {}", dir.display()).into())
}

fn read<T: for<'de> Deserialize<'de>>(dir: &Path, file: &str) -> Result<Vec<T>, Error> {
    let path = find(dir, file)?;
    let mut reader = csv::Reader::from_path(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    reader
        .deserialize()
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{}: {e}", path.display()).into())
}

/// Imports every CNF food in `dir` in one transaction.
pub fn import(conn: &mut Connection, dir: &Path) -> Result<ImportStats, Error> {
    let mut nutrients = nutrients_by_food(read(dir, "nutrient_amount.csv")?);
    let mut portions = portions_by_food(
        read(dir, "measure_name.csv")?,
        read(dir, "measure_weight_conversion.csv")?,
    );
    let foods: Vec<FoodRow> = read(dir, "food_name.csv")?;

    let tx = conn.transaction()?;
    let mut stats = ImportStats::default();
    for row in foods {
        let food = NewFood {
            source: FoodSource::Cnf,
            source_id: Some(row.code.to_string()),
            aliases: aliases(&row),
            name: row.name_en,
            brand: None,
            nutrients: nutrients.remove(&row.code).unwrap_or_default(),
            portions: portions.remove(&row.code).unwrap_or_default(),
            barcodes: Vec::new(),
        };
        match insert_food(&tx, &food)? {
            Some(_) => stats.added += 1,
            None => stats.skipped += 1,
        }
    }
    tx.commit()?;
    Ok(stats)
}

/// French names and alternate descriptions become search aliases.
fn aliases(row: &FoodRow) -> Option<String> {
    let parts: Vec<&str> = [&row.name_fr, &row.alternate_en, &row.alternate_fr]
        .into_iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn nutrients_by_food(rows: Vec<NutrientAmountRow>) -> HashMap<u32, Vec<(&'static str, f64)>> {
    rows.into_iter()
        .filter(|row| row.amount >= 0.0)
        .filter_map(|row| nutrients::by_number(row.nutrient).map(|n| (row.food, (n.key, row.amount))))
        .fold(HashMap::new(), |mut map, (food, entry)| {
            map.entry(food).or_insert_with(Vec::new).push(entry);
            map
        })
}

fn portions_by_food(
    names: Vec<MeasureNameRow>,
    weights: Vec<MeasureWeightRow>,
) -> HashMap<u32, Vec<NewPortion>> {
    let names: HashMap<u32, String> = names.into_iter().map(|row| (row.code, row.name)).collect();
    weights
        .into_iter()
        .filter(|row| row.kind == HOUSEHOLD_MEASURE)
        .filter_map(|row| {
            let name = names.get(&row.measure)?.trim().to_string();
            portions::is_useful(&name, row.grams).then_some(())?;
            Some((
                row.food,
                NewPortion {
                    name,
                    grams: row.grams,
                    is_label_serving: false,
                },
            ))
        })
        .fold(HashMap::new(), |mut map, (food, portion)| {
            map.entry(food).or_insert_with(Vec::new).push(portion);
            map
        })
        .into_iter()
        .map(|(food, mut list)| {
            list.sort_by_key(|p| portions::display_rank(&p.name));
            (food, list)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_db::foods::{self, search_foods};

    fn fixtures() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cnf")
    }

    #[test]
    fn imports_foods_with_nutrients_and_household_portions() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        let stats = import(&mut conn, &fixtures()).unwrap();
        assert_eq!(stats, ImportStats { added: 2, skipped: 0 });

        let banana = &search_foods(&conn, "banana", 5).unwrap()[0];
        assert_eq!(banana.name, "Banana, raw");

        let portions = foods::portions(&conn, &banana.id).unwrap();
        let names: Vec<_> = portions.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["1 medium", "250 ml sliced"], "refuse measure is skipped");
        assert_eq!(portions[0].grams, 118.0);

        let nutrients = foods::nutrients(&conn, &banana.id).unwrap();
        assert!(nutrients.contains(&("energy".to_string(), 89.0)));
        assert!(
            nutrients.iter().all(|(key, _)| key != "ash"),
            "unknown nutrient codes are dropped"
        );
    }

    #[test]
    fn finds_foods_by_french_name_and_alternate_description() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        import(&mut conn, &fixtures()).unwrap();
        assert_eq!(search_foods(&conn, "banane", 5).unwrap()[0].name, "Banana, raw");
        assert_eq!(search_foods(&conn, "hen egg", 5).unwrap()[0].name, "Egg, whole, raw");
    }

    #[test]
    fn reimporting_skips_existing_foods() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        import(&mut conn, &fixtures()).unwrap();
        let again = import(&mut conn, &fixtures()).unwrap();
        assert_eq!(again, ImportStats { added: 0, skipped: 2 });
    }

    /// Spike: imports the real CNF into `data/spike.sqlite` and prints
    /// searches. Run with
    /// `cargo test -p tracker-import spike_cnf -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the CNF CSVs extracted into data/cnf/"]
    fn spike_cnf() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let db = data.join("spike-cnf.sqlite");
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
        }
        let mut conn = tracker_db::open(&db).unwrap();
        println!("{:?}", import(&mut conn, &data.join("cnf")).unwrap());
        for query in ["banana", "egg", "sourdough", "oat", "greek yogurt"] {
            println!("\n## {query}");
            for food in search_foods(&conn, query, 5).unwrap() {
                let portions: Vec<_> = foods::portions(&conn, &food.id)
                    .unwrap()
                    .into_iter()
                    .map(|p| format!("{} = {} g", p.name, p.grams))
                    .collect();
                println!("- {} [{}]", food.name, portions.join(", "));
            }
        }
    }
}
