//! Open Food Facts API adapter for barcodes absent from the local snapshot.

use serde_json::Value;
use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static LAST_REQUEST: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

fn client() -> &'static reqwest::Client {
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(
                "FitnessTracker/0.1 (self-hosted food diary; contact: server administrator)",
            )
            .timeout(Duration::from_secs(8))
            .build()
            .expect("valid HTTP client")
    })
}

/// Rate-limit requests across concurrent barcode scans. Cache hits never
/// call this function; OFF receives at most one request per second.
pub async fn lookup(code: &str, base_url: &str) -> Result<Option<NewFood>, reqwest::Error> {
    {
        let mut last = LAST_REQUEST.lock().await;
        if let Some(previous) = *last {
            let wait = Duration::from_secs(1).saturating_sub(previous.elapsed());
            tokio::time::sleep(wait).await;
        }
        *last = Some(Instant::now());
    }
    let response = client()
        .get(format!("{base_url}/{code}.json"))
        .query(&[(
            "fields",
            "code,product_name,brands,serving_size,serving_quantity,nutriments",
        )])
        .send()
        .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let body: Value = response.error_for_status()?.json().await?;
    Ok(parse_product(&body))
}

use tracker_core::{barcode, food::FoodSource, nutrients::NutrientUnit};
use tracker_db::foods::{NewFood, NewPortion};

const NUTRIENTS: &[(&str, &str)] = &[
    ("fat", "fat"),
    ("saturated-fat", "saturated_fat"),
    ("trans-fat", "trans_fat"),
    ("monounsaturated-fat", "monounsaturated_fat"),
    ("polyunsaturated-fat", "polyunsaturated_fat"),
    ("omega-3-fat", "omega_3"),
    ("omega-6-fat", "omega_6"),
    ("cholesterol", "cholesterol"),
    ("carbohydrates", "carbohydrate"),
    ("fiber", "fibre"),
    ("sugars", "sugars"),
    ("added-sugars", "added_sugars"),
    ("polyols", "sugar_alcohols"),
    ("starch", "starch"),
    ("proteins", "protein"),
    ("water", "water"),
    ("caffeine", "caffeine"),
    ("sodium", "sodium"),
    ("potassium", "potassium"),
    ("calcium", "calcium"),
    ("iron", "iron"),
    ("magnesium", "magnesium"),
    ("phosphorus", "phosphorus"),
    ("zinc", "zinc"),
    ("copper", "copper"),
    ("manganese", "manganese"),
    ("selenium", "selenium"),
    ("iodine", "iodide"),
    ("vitamin-a", "vitamin_a"),
    ("vitamin-c", "vitamin_c"),
    ("vitamin-d", "vitamin_d"),
    ("vitamin-e", "vitamin_e"),
    ("vitamin-k", "vitamin_k"),
    ("vitamin-b1", "thiamin"),
    ("vitamin-b2", "riboflavin"),
    ("vitamin-pp", "niacin"),
    ("pantothenic-acid", "pantothenic_acid"),
    ("vitamin-b6", "vitamin_b6"),
    ("biotin", "biotin"),
    ("vitamin-b9", "folate"),
    ("vitamin-b12", "vitamin_b12"),
    ("choline", "choline"),
];

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

fn stored_gtin(code: &str) -> Option<String> {
    barcode::normalize(code).or_else(|| {
        (code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit()))
            .then(|| format!("{code:0>14}"))
    })
}

/// API values are in grams, except energy (kcal/kJ). Preserve unknown
/// fields as missing and never import OFF's alcohol % vol as grams.
pub fn parse_product(response: &Value) -> Option<NewFood> {
    if response.get("status")?.as_i64()? != 1 {
        return None;
    }
    let product = response.get("product")?;
    let code = product.get("code")?.as_str()?;
    let gtin = stored_gtin(code)?;
    let name = product.get("product_name")?.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let facts = product.get("nutriments")?;
    let kcal = facts
        .get("energy-kcal_100g")
        .and_then(number)
        .or_else(|| {
            facts
                .get("energy-kj_100g")
                .and_then(number)
                .map(|v| v / 4.184)
        })
        .or_else(|| facts.get("energy_100g").and_then(number).map(|v| v / 4.184))?;
    if !(0.0..=950.0).contains(&kcal) {
        return None;
    }
    let mut values = vec![("energy", kcal)];
    for &(off_key, registry_key) in NUTRIENTS {
        let Some(grams) = facts
            .get(format!("{off_key}_100g"))
            .and_then(number)
            .filter(|g| (0.0..=100.0).contains(g))
        else {
            continue;
        };
        let nutrient = tracker_core::nutrients::by_key(registry_key).expect("registry key");
        let factor = match nutrient.unit {
            NutrientUnit::Gram | NutrientUnit::Kilocalorie => 1.0,
            NutrientUnit::Milligram => 1000.0,
            NutrientUnit::Microgram => 1_000_000.0,
        };
        values.push((nutrient.key, grams * factor));
    }
    let brand = product
        .get("brands")
        .and_then(Value::as_str)
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let text = product
        .get("serving_size")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let grams = product
        .get("serving_quantity")
        .and_then(number)
        .filter(|g| *g > 0.0 && !tracker_core::portions::mentions_millilitres(text));
    let portions = grams
        .map(|grams| {
            let name = if text.is_empty() || text.parse::<f64>().is_ok() || text.ends_with(" g") {
                format!("1 serving ({grams} g)")
            } else {
                text.into()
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
        nutrients: values,
        portions,
        barcodes: vec![gtin],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_and_http_characterize_shared_values_and_legacy_differences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("products.csv");
        std::fs::write(&path, "code\tproduct_name\tbrands\tcountries_tags\tserving_size\tserving_quantity\tenergy-kcal_100g\tenergy-kj_100g\tenergy_100g\tfat_100g\tsodium_100g\tvitamin-d_100g\talpha-linolenic-acid_100g\n06407014\tFood\tBrand, Other\ten:canada\t\t30\t\t836.8\t\t0\t0.25\t0.000001\t0.5\n").unwrap();
        let mut conn = tracker_db::open_in_memory().unwrap();
        tracker_import::off::import(&mut conn, &path, &["en:canada"]).unwrap();
        let csv = tracker_db::foods::foods_by_barcode(&conn, "00000006407014")
            .unwrap()
            .remove(0);
        let http = parse_product(&serde_json::json!({"status":1,"product":{
            "code":"06407014", "product_name":"Food", "brands":"Brand, Other",
            "serving_size":"", "serving_quantity":30, "nutriments":{
                "energy-kj_100g":836.8, "fat_100g":0, "sodium_100g":0.25,
                "vitamin-d_100g":0.000001, "alpha-linolenic-acid_100g":0.5
            }
        }}))
        .unwrap();
        assert_eq!(csv.name, http.name);
        assert_eq!(csv.brand, http.brand);
        let csv_nutrients = tracker_db::foods::nutrients(&conn, &csv.id).unwrap();
        for (key, amount) in &http.nutrients {
            assert_eq!(
                csv_nutrients
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| *v),
                Some(*amount)
            );
        }
        assert!(http.nutrients.contains(&("fat", 0.0)));
        assert!(!http.nutrients.iter().any(|(key, _)| *key == "protein"));
        assert!(
            csv_nutrients
                .iter()
                .any(|(key, value)| key == "omega_3_ala" && *value == 0.5)
        );
        assert!(!http.nutrients.iter().any(|(key, _)| *key == "omega_3_ala"));
        let csv_portions = tracker_db::foods::portions(&conn, &csv.id).unwrap();
        assert_eq!(csv_portions[0].name, "1 serving");
        assert_eq!(http.portions[0].name, "1 serving (30 g)");
        assert_eq!(csv_portions[0].grams, http.portions[0].grams);
    }

    #[test]
    fn does_not_treat_liquid_volume_as_mass() {
        let response = serde_json::json!({"status":1,"product":{
            "code":"06407014", "product_name":"Drink", "serving_size":"1 bottle (250 ml)",
            "serving_quantity":250,"nutriments":{"energy-kcal_100g":42}
        }});
        assert!(parse_product(&response).unwrap().portions.is_empty());
    }

    #[test]
    fn converts_micronutrients_and_energy_and_keeps_upc_e() {
        let product = serde_json::json!({"status":1,"product":{
            "code":"06407014", "product_name":"All-Bran Buds", "brands":"Kellogg's",
            "serving_size":"1 cup (30 g)", "serving_quantity":30,
            "nutriments":{"energy-kj_100g":836.8,"sodium_100g":0.633,
                "vitamin-d_100g":0.000001,"proteins_100g":12,"alcohol_100g":5}
        }});
        let food = parse_product(&product).unwrap();
        assert_eq!(food.barcodes, ["00000006407014"]);
        assert_eq!(
            food.nutrients
                .iter()
                .find(|(key, _)| *key == "sodium")
                .unwrap()
                .1,
            633.0
        );
        assert_eq!(
            food.nutrients
                .iter()
                .find(|(key, _)| *key == "vitamin_d")
                .unwrap()
                .1,
            1.0
        );
        assert!(!food.nutrients.iter().any(|(key, _)| *key == "alcohol"));
        assert_eq!(food.portions[0].name, "1 cup (30 g)");
    }
}
