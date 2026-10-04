//! USDA FoodData Central (public domain) CSV downloads.
//!
//! Each dataset is extracted into its own directory. Files are streamed
//! so the 1.4 GB Branded `food_nutrient.csv` never sits in memory.
//! Nutrient amounts are per 100 g (per 100 mL for some branded liquids).

use crate::{Error, ImportStats};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tracker_core::food::FoodSource;
use tracker_core::{barcode, nutrients, portions};
use tracker_db::foods::{self, NewFood, NewPortion};
use tracker_db::rusqlite::Connection;

/// Which FoodData Central download a directory holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dataset {
    Foundation,
    SrLegacy,
    Fndds,
    Branded,
}

impl Dataset {
    /// The file listing the finished foods of this dataset. `food.csv`
    /// also holds lab samples (Foundation) that must be skipped.
    fn selection_file(self) -> &'static str {
        match self {
            Self::Foundation => "foundation_food.csv",
            Self::SrLegacy => "sr_legacy_food.csv",
            Self::Fndds => "survey_fndds_food.csv",
            Self::Branded => "branded_food.csv",
        }
    }
}

/// Energy computed with Atwater factors; used only when a food has no
/// standard energy value (common in Foundation foods). Specific wins.
const ATWATER_SPECIFIC: u16 = 958;
const ATWATER_GENERAL: u16 = 957;
const UNDETERMINED_UNIT: u32 = 9999;

#[derive(Deserialize)]
struct NutrientRow {
    id: u32,
    nutrient_nbr: Option<f64>,
}

#[derive(Deserialize)]
struct SelectedRow {
    fdc_id: u32,
}

#[derive(Deserialize)]
struct FoodRow {
    fdc_id: u32,
    description: String,
}

#[derive(Deserialize)]
struct MeasureUnitRow {
    id: u32,
    name: String,
}

/// `fdc_id` is optional: Foundation's `food_portion.csv` has orphan rows.
#[derive(Deserialize)]
struct PortionRow {
    fdc_id: Option<u32>,
    amount: Option<f64>,
    measure_unit_id: Option<u32>,
    portion_description: String,
    modifier: String,
    gram_weight: Option<f64>,
}

#[derive(Deserialize)]
struct FoodNutrientRow {
    fdc_id: Option<u32>,
    nutrient_id: u32,
    amount: Option<f64>,
}

#[derive(Deserialize)]
struct BrandedRow {
    fdc_id: u32,
    brand_owner: String,
    brand_name: String,
    gtin_upc: String,
    serving_size: Option<f64>,
    serving_size_unit: String,
    household_serving_fulltext: String,
    discontinued_date: String,
}

/// Streams rows of `file` in `dir`, calling `f` for each.
fn each<T: DeserializeOwned>(
    dir: &Path,
    file: &str,
    mut f: impl FnMut(T) -> Result<(), Error>,
) -> Result<(), Error> {
    let path = dir.join(file);
    let context = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let mut reader = csv::Reader::from_path(&path).map_err(|e| context(&e))?;
    for row in reader.deserialize() {
        f(row.map_err(|e| context(&e))?)?;
    }
    Ok(())
}

fn collect<T: DeserializeOwned>(dir: &Path, file: &str) -> Result<Vec<T>, Error> {
    let mut rows = Vec::new();
    each(dir, file, |row| {
        rows.push(row);
        Ok(())
    })?;
    Ok(rows)
}

/// Imports one dataset directory in a single transaction.
pub fn import(conn: &mut Connection, dir: &Path, dataset: Dataset) -> Result<ImportStats, Error> {
    let numbers = nutrient_numbers(dir)?;
    let selected = match dataset {
        Dataset::Branded => latest_branded_foods(dir)?,
        _ => collect::<SelectedRow>(dir, dataset.selection_file())?
            .into_iter()
            .map(|row| row.fdc_id)
            .collect(),
    };

    let tx = conn.transaction()?;
    let (food_ids, stats) = insert_foods(&tx, dir, &selected, dataset)?;
    match dataset {
        Dataset::Branded => add_branded_details(&tx, dir, &food_ids)?,
        _ => add_portions(&tx, dir, &food_ids)?,
    }
    add_nutrients(&tx, dir, &food_ids, &numbers)?;
    tx.commit()?;
    Ok(stats)
}

/// Maps FDC nutrient ids to legacy nutrient numbers.
fn nutrient_numbers(dir: &Path) -> Result<HashMap<u32, u16>, Error> {
    Ok(collect::<NutrientRow>(dir, "nutrient.csv")?
        .into_iter()
        .filter_map(|row| Some((row.id, row.nutrient_nbr? as u16)))
        .collect())
}

/// Branded foods have many revisions per product: keep the newest
/// (highest `fdc_id`) per barcode, drop discontinued ones.
fn latest_branded_foods(dir: &Path) -> Result<HashSet<u32>, Error> {
    let mut by_gtin: HashMap<String, u32> = HashMap::new();
    let mut without_gtin = HashSet::new();
    each(dir, "branded_food.csv", |row: BrandedRow| {
        if !row.discontinued_date.is_empty() {
            return Ok(());
        }
        match barcode::normalize(&row.gtin_upc) {
            Some(gtin) => {
                let latest = by_gtin.entry(gtin).or_insert(row.fdc_id);
                *latest = (*latest).max(row.fdc_id);
            }
            None => {
                without_gtin.insert(row.fdc_id);
            }
        }
        Ok(())
    })?;
    Ok(by_gtin.into_values().chain(without_gtin).collect())
}

/// Inserts selected foods; returns FDC id → food id for the new ones.
fn insert_foods(
    conn: &Connection,
    dir: &Path,
    selected: &HashSet<u32>,
    dataset: Dataset,
) -> Result<(HashMap<u32, String>, ImportStats), Error> {
    let mut ids = HashMap::new();
    let mut stats = ImportStats::default();
    each(dir, "food.csv", |row: FoodRow| {
        if !selected.contains(&row.fdc_id) {
            return Ok(());
        }
        let food = NewFood {
            source: FoodSource::Usda,
            source_id: Some(row.fdc_id.to_string()),
            name: row.description,
            brand: None,
            aliases: None,
            nutrients: Vec::new(),
            portions: Vec::new(),
            barcodes: Vec::new(),
        };
        match foods::insert_food(conn, &food)? {
            Some(id) => {
                foods::set_catalogue(conn, &id, dataset == Dataset::Branded)?;
                ids.insert(row.fdc_id, id);
                stats.added += 1;
            }
            None => {
                // Backfill provenance for foods imported before the
                // catalogue column existed, without duplicating portions.
                conn.prepare_cached(
                    "UPDATE foods SET catalogue=?1 WHERE source='usda' AND source_id=?2",
                )?
                .execute(tracker_db::rusqlite::params![
                    if dataset == Dataset::Branded {
                        "branded"
                    } else {
                        "common"
                    },
                    row.fdc_id.to_string()
                ])?;
                stats.skipped += 1;
            }
        }
        Ok(())
    })?;
    Ok((ids, stats))
}

/// Household portions from `food_portion.csv` (Foundation, SR, FNDDS).
fn add_portions(conn: &Connection, dir: &Path, ids: &HashMap<u32, String>) -> Result<(), Error> {
    let units: HashMap<u32, String> = collect::<MeasureUnitRow>(dir, "measure_unit.csv")?
        .into_iter()
        .map(|row| (row.id, row.name))
        .collect();
    let mut by_food: HashMap<u32, Vec<NewPortion>> = HashMap::new();
    each(dir, "food_portion.csv", |row: PortionRow| {
        let grams = row.gram_weight.unwrap_or_default();
        if let Some(fdc_id) = row.fdc_id.filter(|id| ids.contains_key(id))
            && let Some(name) = portion_name(&row, &units)
            && portions::is_useful(&name, grams)
        {
            by_food.entry(fdc_id).or_default().push(NewPortion {
                is_label_serving: name.contains("NLEA serving"),
                name,
                grams,
            });
        }
        Ok(())
    })?;
    for (fdc_id, mut list) in by_food {
        list.sort_by_key(|p| portions::display_rank(&p.name));
        foods::add_portions(conn, &ids[&fdc_id], &list)?;
    }
    Ok(())
}

/// A readable portion name: FNDDS has a full description ("1 cup");
/// SR and Foundation combine amount, unit and modifier ("1 medium (7\"
/// to 7-7/8\" long)", "2 tablespoon").
fn portion_name(row: &PortionRow, units: &HashMap<u32, String>) -> Option<String> {
    let description = row.portion_description.trim();
    if !description.is_empty() && description != "Quantity not specified" {
        return Some(description.to_string());
    }
    let unit = row
        .measure_unit_id
        .filter(|id| *id != UNDETERMINED_UNIT)
        .and_then(|id| units.get(&id))
        .map(String::as_str);
    let modifier = Some(row.modifier.trim())
        .filter(|m| !m.is_empty() && !m.chars().all(|c| c.is_ascii_digit()));
    let describing: Vec<&str> = [unit, modifier].into_iter().flatten().collect();
    if describing.is_empty() {
        return None;
    }
    let amount = format_amount(row.amount.unwrap_or(1.0));
    Some(format!("{amount} {}", describing.join(" ")))
}

fn format_amount(amount: f64) -> String {
    if amount.fract() == 0.0 {
        format!("{amount:.0}")
    } else {
        format!("{amount}")
    }
}

/// Brand, barcode and label serving from `branded_food.csv`.
fn add_branded_details(
    conn: &Connection,
    dir: &Path,
    ids: &HashMap<u32, String>,
) -> Result<(), Error> {
    each(dir, "branded_food.csv", |row: BrandedRow| {
        let Some(id) = ids.get(&row.fdc_id) else {
            return Ok(());
        };
        let brand = [row.brand_name.trim(), row.brand_owner.trim()]
            .into_iter()
            .find(|b| !b.is_empty());
        if let Some(brand) = brand {
            foods::set_brand(conn, id, brand)?;
        }
        if let Some(gtin) = barcode::normalize(&row.gtin_upc) {
            foods::add_barcodes(conn, id, &[gtin])?;
        }
        if let Some(serving) = label_serving(&row) {
            foods::add_portions(conn, id, &[serving])?;
        }
        Ok(())
    })
}

/// The label serving. Millilitre servings assume 1 g/mL, since branded
/// nutrients for liquids are per 100 mL.
fn label_serving(row: &BrandedRow) -> Option<NewPortion> {
    let size = row.serving_size.filter(|s| *s > 0.0)?;
    let unit = row.serving_size_unit.to_lowercase();
    if !matches!(unit.as_str(), "g" | "grm" | "gm" | "ml" | "mlt") {
        return None;
    }
    let text = row.household_serving_fulltext.trim();
    let name = if text.is_empty() || text.eq_ignore_ascii_case("amount per serving") {
        "1 serving".to_string()
    } else {
        text.to_string()
    };
    Some(NewPortion {
        name,
        grams: size,
        is_label_serving: true,
    })
}

/// Streams `food_nutrient.csv`, mapping nutrient numbers through the
/// registry and filling energy from Atwater values where missing.
fn add_nutrients(
    conn: &Connection,
    dir: &Path,
    ids: &HashMap<u32, String>,
    numbers: &HashMap<u32, u16>,
) -> Result<(), Error> {
    let mut atwater: HashMap<u32, (u16, f64)> = HashMap::new();
    each(dir, "food_nutrient.csv", |row: FoodNutrientRow| {
        let (Some(fdc_id), Some(number), Some(amount)) =
            (row.fdc_id, numbers.get(&row.nutrient_id), row.amount)
        else {
            return Ok(());
        };
        let Some(id) = ids.get(&fdc_id) else {
            return Ok(());
        };
        if amount < 0.0 {
            return Ok(());
        }
        if matches!(*number, ATWATER_SPECIFIC | ATWATER_GENERAL) {
            let best = atwater.entry(fdc_id).or_insert((*number, amount));
            if *number == ATWATER_SPECIFIC {
                *best = (*number, amount);
            }
        } else if let Some(nutrient) = nutrients::by_number(*number) {
            foods::set_nutrient(conn, id, nutrient.key, amount)?;
        }
        Ok(())
    })?;
    for (fdc_id, (_, kcal)) in atwater {
        foods::set_nutrient_if_missing(conn, &ids[&fdc_id], "energy", kcal)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_db::foods::{foods_by_barcode, search_foods};

    fn fixtures(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/fdc")
            .join(name)
    }

    #[test]
    fn imports_sr_foods_with_named_portions() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        let stats = import(&mut conn, &fixtures("sr"), Dataset::SrLegacy).unwrap();
        assert_eq!(
            stats,
            ImportStats {
                added: 2,
                skipped: 0
            }
        );

        let banana = &search_foods(&conn, "bananas", 5).unwrap()[0];
        let catalogue: String = conn
            .query_row(
                "SELECT catalogue FROM foods WHERE id=?1",
                [&banana.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(catalogue, "common");
        let names: Vec<_> = foods::portions(&conn, &banana.id)
            .unwrap()
            .into_iter()
            .map(|p| (p.name, p.grams, p.is_label_serving))
            .collect();
        assert_eq!(
            names,
            [
                ("1 medium (7\" to 7-7/8\" long)".to_string(), 118.0, false),
                ("1 NLEA serving".to_string(), 126.0, true),
                ("2 tablespoon".to_string(), 30.0, false),
            ]
        );
        let nutrients = foods::nutrients(&conn, &banana.id).unwrap();
        assert!(
            nutrients.contains(&("energy".into(), 89.0)),
            "208 wins over Atwater"
        );
    }

    #[test]
    fn skips_foods_not_in_the_selection_file() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        import(&mut conn, &fixtures("sr"), Dataset::SrLegacy).unwrap();
        assert!(search_foods(&conn, "sample", 5).unwrap().is_empty());
    }

    #[test]
    fn falls_back_to_atwater_energy() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        import(&mut conn, &fixtures("sr"), Dataset::SrLegacy).unwrap();
        let kale = &search_foods(&conn, "kale", 5).unwrap()[0];
        let nutrients = foods::nutrients(&conn, &kale.id).unwrap();
        assert!(
            nutrients.contains(&("energy".into(), 43.0)),
            "specific over general"
        );
    }

    /// Spike: imports CNF and all four FDC datasets into
    /// a temporary database, timing each, then prints searches. Run with
    /// `cargo test --release -p tracker-import spike_all -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs data/cnf and data/fdc/{foundation,sr-legacy,fndds,branded}"]
    fn spike_all() {
        let data = crate::spike::data_dir();
        let (_dir, mut conn) = crate::spike::fresh_db("spike.sqlite");
        let started = std::time::Instant::now();
        println!(
            "cnf: {:?}",
            crate::cnf::import(&mut conn, &data.join("cnf")).unwrap()
        );
        for (dir, dataset) in [
            ("foundation", Dataset::Foundation),
            ("sr-legacy", Dataset::SrLegacy),
            ("fndds", Dataset::Fndds),
            ("branded", Dataset::Branded),
        ] {
            let stats = import(&mut conn, &data.join("fdc").join(dir), dataset).unwrap();
            println!("{dir}: {stats:?} after {:?}", started.elapsed());
        }
        let barcodes: usize = conn
            .query_row("SELECT count(*) FROM barcodes", [], |row| row.get(0))
            .unwrap();
        println!("barcodes: {barcodes}");
        crate::spike::print_searches(
            &conn,
            &[
                "banana",
                "egg whole raw",
                "sourdough",
                "greek yogurt",
                "protein bar",
                "cheerios",
            ],
        );
    }

    /// Spike: looks up the user's Canadian barcodes in `data/spike.sqlite`
    /// (built by the catalogue CLI command).
    #[test]
    #[ignore = "needs data/spike.sqlite from the catalogue command"]
    fn spike_barcodes() {
        let conn = tracker_db::open(&crate::spike::data_dir().join("spike.sqlite")).unwrap();
        for scanned in [
            "06407014",
            "064100144521",
            "059749898782",
            "8720182046987",
            "065684118045",
        ] {
            let gtin = barcode::lookup_candidates(scanned);
            let found: Vec<_> = gtin
                .iter()
                .flat_map(|gtin| foods_by_barcode(&conn, gtin).unwrap())
                .collect();
            let names: Vec<_> = found
                .iter()
                .map(|f| format!("{} ({})", f.name, f.brand.as_deref().unwrap_or("-")))
                .collect();
            println!("{scanned} -> {gtin:?}: {names:?}");
        }
    }

    #[test]
    fn imports_latest_branded_revision_with_barcode_brand_and_label_serving() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        let stats = import(&mut conn, &fixtures("branded"), Dataset::Branded).unwrap();
        assert_eq!(
            stats.added, 1,
            "older revision and discontinued product skipped"
        );

        let found = foods_by_barcode(&conn, "00027000612323").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].brand.as_deref(), Some("QUAKER"));
        let catalogue: String = conn
            .query_row(
                "SELECT catalogue FROM foods WHERE id=?1",
                [&found[0].id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(catalogue, "branded");
        assert_eq!(
            import(&mut conn, &fixtures("branded"), Dataset::Branded)
                .unwrap()
                .skipped,
            1
        );
        let catalogue: String = conn
            .query_row(
                "SELECT catalogue FROM foods WHERE id=?1",
                [&found[0].id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(catalogue, "branded");

        let serving = &foods::portions(&conn, &found[0].id).unwrap()[0];
        assert_eq!((serving.name.as_str(), serving.grams), ("1/2 cup", 40.0));
        assert!(serving.is_label_serving);
        assert!(
            foods::nutrients(&conn, &found[0].id)
                .unwrap()
                .contains(&("protein".into(), 12.5))
        );
    }
}
