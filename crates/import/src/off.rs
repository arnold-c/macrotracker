//! Open Food Facts CSV export (`en.openfoodfacts.org.products.csv[.gz]`,
//! ODbL). Tab-separated, unquoted, ~200 columns; columns are looked up by
//! header name. All `*_100g` nutrient values are in grams (energy in kcal
//! or kJ), per 100 g or 100 mL.

use crate::{Error, ImportStats};
use csv::ByteRecord;
use flate2::read::MultiGzDecoder;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use tracker_core::barcode;
use tracker_core::food::FoodSource;
use tracker_core::nutrients::{self, NutrientUnit};
use tracker_db::foods::{NewFood, NewPortion, insert_food};
use tracker_db::rusqlite::Connection;

const KJ_PER_KCAL: f64 = 4.184;
/// Pure fat is ~900 kcal/100 g; anything above is a data error.
const MAX_KCAL_PER_100G: f64 = 950.0;

/// OFF nutrient column → registry key. Amounts are converted from grams
/// to the registry unit. `alcohol_100g` is % vol in OFF, so it is left out.
const NUTRIENT_COLUMNS: &[(&str, &str)] = &[
    ("fat_100g", "fat"),
    ("saturated-fat_100g", "saturated_fat"),
    ("trans-fat_100g", "trans_fat"),
    ("monounsaturated-fat_100g", "monounsaturated_fat"),
    ("polyunsaturated-fat_100g", "polyunsaturated_fat"),
    ("omega-3-fat_100g", "omega_3"),
    ("alpha-linolenic-acid_100g", "omega_3_ala"),
    ("eicosapentaenoic-acid_100g", "omega_3_epa"),
    ("docosahexaenoic-acid_100g", "omega_3_dha"),
    ("omega-6-fat_100g", "omega_6"),
    ("cholesterol_100g", "cholesterol"),
    ("carbohydrates_100g", "carbohydrate"),
    ("fiber_100g", "fibre"),
    ("soluble-fiber_100g", "soluble_fibre"),
    ("insoluble-fiber_100g", "insoluble_fibre"),
    ("sugars_100g", "sugars"),
    ("added-sugars_100g", "added_sugars"),
    ("polyols_100g", "sugar_alcohols"),
    ("starch_100g", "starch"),
    ("proteins_100g", "protein"),
    ("water_100g", "water"),
    ("caffeine_100g", "caffeine"),
    ("sodium_100g", "sodium"),
    ("potassium_100g", "potassium"),
    ("calcium_100g", "calcium"),
    ("iron_100g", "iron"),
    ("magnesium_100g", "magnesium"),
    ("phosphorus_100g", "phosphorus"),
    ("zinc_100g", "zinc"),
    ("copper_100g", "copper"),
    ("manganese_100g", "manganese"),
    ("selenium_100g", "selenium"),
    ("iodine_100g", "iodide"),
    ("chromium_100g", "chromium"),
    ("molybdenum_100g", "molybdenum"),
    ("chloride_100g", "chloride"),
    ("vitamin-a_100g", "vitamin_a"),
    ("vitamin-c_100g", "vitamin_c"),
    ("vitamin-d_100g", "vitamin_d"),
    ("vitamin-e_100g", "vitamin_e"),
    ("vitamin-k_100g", "vitamin_k"),
    ("vitamin-b1_100g", "thiamin"),
    ("vitamin-b2_100g", "riboflavin"),
    ("vitamin-pp_100g", "niacin"),
    ("pantothenic-acid_100g", "pantothenic_acid"),
    ("vitamin-b6_100g", "vitamin_b6"),
    ("biotin_100g", "biotin"),
    ("vitamin-b9_100g", "folate"),
    ("vitamin-b12_100g", "vitamin_b12"),
    ("choline_100g", "choline"),
];

/// Grams → the registry unit.
fn from_grams(unit: NutrientUnit) -> f64 {
    match unit {
        NutrientUnit::Gram | NutrientUnit::Kilocalorie => 1.0,
        NutrientUnit::Milligram => 1e3,
        NutrientUnit::Microgram => 1e6,
    }
}

/// Column indices resolved from the header row.
struct Columns {
    code: usize,
    name: usize,
    brands: usize,
    countries: usize,
    serving_size: usize,
    serving_quantity: usize,
    kcal: usize,
    kj: usize,
    energy: usize,
    nutrients: Vec<(usize, &'static str, f64)>,
}

impl Columns {
    fn resolve(headers: &ByteRecord) -> Result<Self, Error> {
        let index: HashMap<&[u8], usize> =
            headers.iter().enumerate().map(|(i, h)| (h, i)).collect();
        let find = |name: &str| {
            index
                .get(name.as_bytes())
                .copied()
                .ok_or_else(|| Error::from(format!("OFF export has no `{name}` column")))
        };
        let nutrients = NUTRIENT_COLUMNS
            .iter()
            .filter_map(|(column, key)| {
                let nutrient = nutrients::by_key(key).expect("registry key");
                Some((
                    *index.get(column.as_bytes())?,
                    nutrient.key,
                    from_grams(nutrient.unit),
                ))
            })
            .collect();
        Ok(Self {
            code: find("code")?,
            name: find("product_name")?,
            brands: find("brands")?,
            countries: find("countries_tags")?,
            serving_size: find("serving_size")?,
            serving_quantity: find("serving_quantity")?,
            kcal: find("energy-kcal_100g")?,
            kj: find("energy-kj_100g")?,
            energy: find("energy_100g")?,
            nutrients,
        })
    }
}

fn text(record: &ByteRecord, index: usize) -> &str {
    record
        .get(index)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .map(str::trim)
        .unwrap_or_default()
}

fn number(record: &ByteRecord, index: usize) -> Option<f64> {
    text(record, index)
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite())
}

/// Opens the export, transparently decompressing `.gz`.
fn open(path: &Path) -> Result<Box<dyn Read>, Error> {
    let file = BufReader::with_capacity(1 << 20, File::open(path)?);
    Ok(if path.extension().is_some_and(|ext| ext == "gz") {
        Box::new(MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    })
}

/// Imports products sold in any of `countries` (OFF tags, e.g.
/// `en:canada`) that have a name, a barcode and a plausible energy value.
pub fn import(
    conn: &mut Connection,
    path: &Path,
    countries: &[&str],
) -> Result<ImportStats, Error> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b'\t')
        .quoting(false)
        .flexible(true)
        .from_reader(open(path)?);
    let columns = Columns::resolve(reader.byte_headers()?)?;

    let tx = conn.transaction()?;
    let mut stats = ImportStats::default();
    let mut record = ByteRecord::new();
    while reader.read_byte_record(&mut record)? {
        let sold_here = text(&record, columns.countries)
            .split(',')
            .any(|tag| countries.contains(&tag.trim()));
        if !sold_here {
            continue;
        }
        let Some(food) = product(&record, &columns) else {
            continue;
        };
        match insert_food(&tx, &food)? {
            Some(_) => stats.added += 1,
            None => stats.skipped += 1,
        }
    }
    tx.commit()?;
    Ok(stats)
}

/// Converts one row, or `None` if it is unusable.
fn product(record: &ByteRecord, columns: &Columns) -> Option<NewFood> {
    let code = text(record, columns.code);
    let gtin = stored_gtin(code)?;
    let name = text(record, columns.name);
    if name.is_empty() {
        return None;
    }
    let kcal =
        energy_kcal(record, columns).filter(|kcal| (0.0..=MAX_KCAL_PER_100G).contains(kcal))?;
    let nutrients = std::iter::once(("energy", kcal))
        .chain(columns.nutrients.iter().filter_map(|(index, key, factor)| {
            number(record, *index)
                .filter(|grams| (0.0..=100.0).contains(grams))
                .map(|grams| (*key, grams * factor))
        }))
        .collect();
    let brand = text(record, columns.brands)
        .split(',')
        .next()
        .map(str::trim);
    Some(NewFood {
        source: FoodSource::OpenFoodFacts,
        source_id: Some(code.to_string()),
        name: name.to_string(),
        brand: brand.filter(|b| !b.is_empty()).map(str::to_string),
        aliases: None,
        nutrients,
        portions: label_serving(record, columns).into_iter().collect(),
        barcodes: vec![gtin],
    })
}

/// The GTIN to store: normalised when valid; 8-digit codes that fail the
/// EAN-8 check are UPC-E stored as-is (see `barcode::lookup_candidates`).
fn stored_gtin(code: &str) -> Option<String> {
    barcode::normalize(code).or_else(|| {
        (code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit()))
            .then(|| format!("{code:0>14}"))
    })
}

fn energy_kcal(record: &ByteRecord, columns: &Columns) -> Option<f64> {
    number(record, columns.kcal)
        .or_else(|| number(record, columns.kj).map(|kj| kj / KJ_PER_KCAL))
        .or_else(|| number(record, columns.energy).map(|kj| kj / KJ_PER_KCAL))
}

/// The label serving; `serving_quantity` can also be mL, which cannot be
/// converted to mass without this product's density.
fn label_serving(record: &ByteRecord, columns: &Columns) -> Option<NewPortion> {
    let grams = number(record, columns.serving_quantity).filter(|g| *g > 0.0)?;
    let text = text(record, columns.serving_size);
    if tracker_core::portions::mentions_millilitres(text) {
        return None;
    }
    let name = if text.is_empty() || text.parse::<f64>().is_ok() {
        "1 serving".to_string()
    } else {
        text.to_string()
    };
    Some(NewPortion {
        name,
        grams,
        is_label_serving: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_db::foods::{self, foods_by_barcode};

    const NORTH_AMERICA: &[&str] = &["en:canada", "en:united-states"];

    fn fixture() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/off/products.csv")
    }

    fn imported() -> Connection {
        let mut conn = tracker_db::open_in_memory().unwrap();
        let stats = import(&mut conn, &fixture(), NORTH_AMERICA).unwrap();
        assert_eq!(
            stats.added, 3,
            "French, nameless and energy-less rows skipped"
        );
        conn
    }

    fn nutrient(conn: &Connection, food_id: &str, key: &str) -> Option<f64> {
        foods::nutrients(conn, food_id)
            .unwrap()
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, amount)| amount)
    }

    #[test]
    fn converts_grams_to_registry_units() {
        let conn = imported();
        let flakes = &foods_by_barcode(&conn, "00064100144521").unwrap()[0];
        assert_eq!(flakes.name, "Corn Flakes");
        assert_eq!(flakes.brand.as_deref(), Some("Kellogg's"));
        assert_eq!(nutrient(&conn, &flakes.id, "sodium"), Some(655.0), "g → mg");
        assert_eq!(nutrient(&conn, &flakes.id, "protein"), Some(6.9));
        let serving = &foods::portions(&conn, &flakes.id).unwrap()[0];
        assert_eq!(
            (serving.name.as_str(), serving.grams),
            ("1 serving (29 g)", 29.0)
        );
    }

    #[test]
    fn derives_kcal_from_kj() {
        let conn = imported();
        let soda = &foods_by_barcode(&conn, "00012000001086").unwrap()[0];
        assert_eq!(
            nutrient(&conn, &soda.id, "energy"),
            Some(41.84 / KJ_PER_KCAL)
        );
        let serving = &foods::portions(&conn, &soda.id).unwrap()[0];
        assert_eq!(
            serving.name, "1 serving",
            "numeric-only serving text replaced"
        );
    }

    #[test]
    fn ignores_volume_servings_without_density() {
        let data = "code\tproduct_name\tbrands\tcountries_tags\tserving_size\tserving_quantity\tenergy-kcal_100g\tenergy-kj_100g\tenergy_100g\n0064100144521\tDrink\tBrand\ten:canada\t1 bottle (250 ml)\t250\t50\t\t\n";
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(b'\t')
            .from_reader(data.as_bytes());
        let columns = Columns::resolve(&reader.byte_headers().unwrap().clone()).unwrap();
        let row = reader.byte_records().next().unwrap().unwrap();
        let food = product(&row, &columns).unwrap();
        assert!(food.portions.is_empty());
    }

    #[test]
    fn stores_upc_e_codes_as_is() {
        let conn = imported();
        let lookups: Vec<_> = barcode::lookup_candidates("06407014")
            .iter()
            .flat_map(|gtin| foods_by_barcode(&conn, gtin).unwrap())
            .collect();
        assert_eq!(lookups[0].name, "All-Bran Buds");
    }

    /// Spike: imports the real export into `data/spike.sqlite` (built by
    /// `spike_all`), then looks up the user's barcodes. Run with
    /// `cargo test --release -p tracker-import spike_off -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs data/off/en.openfoodfacts.org.products.csv[.gz] and data/spike.sqlite"]
    fn spike_off() {
        let data = crate::spike::data_dir();
        let mut conn = tracker_db::open(&data.join("spike.sqlite")).unwrap();
        let csv = data.join("off/en.openfoodfacts.org.products.csv");
        let path = if csv.exists() {
            csv
        } else {
            csv.with_extension("csv.gz")
        };
        let started = std::time::Instant::now();
        let stats = import(&mut conn, &path, NORTH_AMERICA).unwrap();
        println!("off: {stats:?} in {:?}", started.elapsed());
        for scanned in [
            "06407014",
            "064100144521",
            "059749898782",
            "8720182046987",
            "065684118045",
        ] {
            let found: Vec<_> = barcode::lookup_candidates(scanned)
                .iter()
                .flat_map(|gtin| foods_by_barcode(&conn, gtin).unwrap())
                .map(|f| {
                    let serving = foods::portions(&conn, &f.id).unwrap().into_iter().next();
                    format!(
                        "[{}] {} ({:?}) {:?}",
                        f.source,
                        f.name,
                        f.brand,
                        serving.map(|p| (p.name, p.grams))
                    )
                })
                .collect();
            println!("{scanned}: {found:?}");
        }
        crate::spike::print_searches(
            &conn,
            &["liberte greek", "corn flakes", "president's choice"],
        );
    }
}
