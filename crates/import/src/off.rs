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

/// Registry metadata is invariant across products; resolve it once instead
/// of searching the registry for each nutrient of every streamed row.
static NUTRIENT_FIELDS: std::sync::LazyLock<Vec<(&'static str, &'static str, f64)>> =
    std::sync::LazyLock::new(|| {
        NUTRIENT_COLUMNS
            .iter()
            .map(|(column, key)| {
                let nutrient = nutrients::by_key(key).expect("registry key");
                (*column, nutrient.key, from_grams(nutrient.unit))
            })
            .collect()
    });

/// Header indices are resolved once; normalization reads fields without
/// constructing a JSON object (or copying any field) for each streamed row.
struct Columns {
    indices: HashMap<String, usize>,
    countries: usize,
}

impl Columns {
    fn resolve(headers: &ByteRecord) -> Result<Self, Error> {
        let indices: HashMap<String, usize> = headers
            .iter()
            .enumerate()
            .filter_map(|(index, header)| {
                std::str::from_utf8(header)
                    .ok()
                    .map(|header| (header.to_owned(), index))
            })
            .collect();
        for name in [
            "code",
            "product_name",
            "brands",
            "countries_tags",
            "serving_size",
            "serving_quantity",
            "energy-kcal_100g",
            "energy-kj_100g",
            "energy_100g",
        ] {
            if !indices.contains_key(name) {
                return Err(format!("OFF export has no `{name}` column").into());
            }
        }
        Ok(Self {
            countries: indices["countries_tags"],
            indices,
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
    text(record, index).parse().ok()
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
    normalize_product(
        |key| Some(text(record, *columns.indices.get(key)?)),
        |key| number(record, *columns.indices.get(key)?),
        ServingNames::Csv,
    )
}

/// Existing transports have different unnamed-serving display conventions.
/// This affects only labels, never serving mass or nutrient interpretation.
#[derive(Clone, Copy)]
pub enum ServingNames {
    Csv,
    Http,
}

/// Normalize OFF fields independently of transport. Unknown nutrients remain
/// absent, energy must be plausible, and volume alone never implies mass.
pub fn normalize_product<'a>(
    text: impl Fn(&str) -> Option<&'a str>,
    number: impl Fn(&str) -> Option<f64>,
    names: ServingNames,
) -> Option<NewFood> {
    let finite = |key: &str| number(key).filter(|n| n.is_finite());
    let code = text("code")?;
    let gtin = stored_gtin(code)?;
    let name = text("product_name")?.trim();
    if name.is_empty() {
        return None;
    }
    let kcal = finite("energy-kcal_100g")
        .or_else(|| finite("energy-kj_100g").map(|kj| kj / KJ_PER_KCAL))
        .or_else(|| finite("energy_100g").map(|kj| kj / KJ_PER_KCAL))
        .filter(|kcal| (0.0..=MAX_KCAL_PER_100G).contains(kcal))?;
    let nutrients = std::iter::once(("energy", kcal))
        .chain(NUTRIENT_FIELDS.iter().filter_map(|(column, key, factor)| {
            let grams = finite(column).filter(|grams| (0.0..=100.0).contains(grams))?;
            Some((*key, grams * factor))
        }))
        .collect();
    let brand = text("brands")
        .and_then(|brand| brand.split(',').next())
        .map(str::trim)
        .filter(|brand| !brand.is_empty())
        .map(str::to_owned);
    let serving = text("serving_size").unwrap_or("").trim();
    let portions = finite("serving_quantity")
        .filter(|grams| *grams > 0.0 && !tracker_core::portions::mentions_millilitres(serving))
        .map(|grams| {
            let unnamed = serving.is_empty()
                || serving.parse::<f64>().is_ok()
                || (matches!(names, ServingNames::Http) && serving.ends_with(" g"));
            let name = if unnamed {
                match names {
                    ServingNames::Csv => "1 serving".into(),
                    ServingNames::Http => format!("1 serving ({grams} g)"),
                }
            } else {
                serving.into()
            };
            NewPortion {
                name,
                grams,
                is_label_serving: true,
            }
        })
        .into_iter()
        .collect();
    Some(NewFood {
        source: FoodSource::OpenFoodFacts,
        source_id: Some(code.into()),
        name: name.into(),
        brand,
        aliases: None,
        nutrients,
        portions,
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
    fn normalization_rejects_implausible_energy_and_preserves_missing_values() {
        let normalize = |fields: &[(&str, f64)]| {
            normalize_product(
                |key| match key {
                    "code" => Some("06407014"),
                    "product_name" => Some("Food"),
                    _ => None,
                },
                |key| {
                    fields
                        .iter()
                        .find(|(field, _)| *field == key)
                        .map(|(_, value)| *value)
                },
                ServingNames::Csv,
            )
        };
        assert!(normalize(&[]).is_none());
        for value in [-1.0, 951.0, f64::INFINITY, f64::NAN] {
            assert!(normalize(&[("energy-kcal_100g", value)]).is_none());
        }
        let food = normalize(&[
            ("energy-kcal_100g", 0.0),
            ("fat_100g", 0.0),
            ("proteins_100g", -1.0),
            ("sodium_100g", f64::NAN),
            ("serving_quantity", f64::INFINITY),
        ])
        .unwrap();
        assert_eq!(food.nutrients, [("energy", 0.0), ("fat", 0.0)]);
        assert!(food.portions.is_empty());
        assert_eq!(food.barcodes, ["00000006407014"]);
        assert_eq!(
            normalize(&[("energy_100g", 418.4)]).unwrap().nutrients,
            [("energy", 418.4 / KJ_PER_KCAL)]
        );
        assert_eq!(
            normalize(&[("energy-kcal_100g", 100.0), ("energy-kj_100g", 836.8)])
                .unwrap()
                .nutrients,
            [("energy", 100.0)]
        );
    }

    #[test]
    fn serving_names_preserve_transport_policy_without_changing_mass() {
        for (text, csv, http) in [
            ("", "1 serving", "1 serving (30 g)"),
            ("30", "1 serving", "1 serving (30 g)"),
            ("30 g", "30 g", "1 serving (30 g)"),
            ("1 cup (30 g)", "1 cup (30 g)", "1 cup (30 g)"),
        ] {
            let normalize = |names| {
                normalize_product(
                    |key| match key {
                        "code" => Some("06407014"),
                        "product_name" => Some("Food"),
                        "serving_size" => Some(text),
                        _ => None,
                    },
                    |key| match key {
                        "energy-kcal_100g" => Some(100.0),
                        "serving_quantity" => Some(30.0),
                        _ => None,
                    },
                    names,
                )
                .unwrap()
            };
            let csv_food = normalize(ServingNames::Csv);
            let http_food = normalize(ServingNames::Http);
            assert_eq!(csv_food.portions[0].name, csv);
            assert_eq!(http_food.portions[0].name, http);
            assert_eq!(csv_food.portions[0].grams, http_food.portions[0].grams);
        }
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

    /// Spike: imports the real export into a temporary database,
    /// then looks up the user's barcodes. Run with
    /// `cargo test --release -p tracker-import spike_off -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs data/off/en.openfoodfacts.org.products.csv[.gz]"]
    fn spike_off() {
        let data = crate::spike::data_dir();
        let (_dir, mut conn) = crate::spike::fresh_db("spike-off.sqlite");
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
