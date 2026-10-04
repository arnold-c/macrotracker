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

use tracker_db::foods::NewFood;
use tracker_import::off::{ServingNames, normalize_product};

/// API values are in grams, except energy (kcal/kJ). Preserve unknown
/// fields as missing and never import OFF's alcohol % vol as grams.
pub fn parse_product(response: &Value) -> Option<NewFood> {
    if response.get("status")?.as_i64()? != 1 {
        return None;
    }
    let product = response.get("product")?;
    let facts = product.get("nutriments")?;
    normalize_product(
        |key| product.get(key).and_then(Value::as_str),
        |key| {
            let fields = if key.ends_with("_100g") {
                facts
            } else {
                product
            };
            fields.get(key).and_then(Value::as_f64)
        },
        ServingNames::Http,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_and_http_share_nutrients_and_preserve_serving_labels() {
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
        assert!(http.nutrients.contains(&("omega_3_ala", 0.5)));
        assert_eq!(csv_nutrients.len(), http.nutrients.len());
        let csv_portions = tracker_db::foods::portions(&conn, &csv.id).unwrap();
        assert_eq!(csv_portions[0].name, "1 serving");
        assert_eq!(http.portions[0].name, "1 serving (30 g)");
        assert_eq!(csv_portions[0].grams, http.portions[0].grams);
    }

    #[test]
    fn http_imports_the_complete_shared_nutrient_set() {
        let food = parse_product(&serde_json::json!({"status":1,"product":{
            "code":"06407014", "product_name":"Food", "nutriments":{
                "energy-kcal_100g":100, "alpha-linolenic-acid_100g":0.5,
                "eicosapentaenoic-acid_100g":0.2, "docosahexaenoic-acid_100g":0.3,
                "soluble-fiber_100g":2, "insoluble-fiber_100g":3,
                "chromium_100g":0.000001, "molybdenum_100g":0.000002,
                "chloride_100g":0.1
            }
        }}))
        .unwrap();
        for expected in [
            ("omega_3_ala", 0.5),
            ("omega_3_epa", 0.2),
            ("omega_3_dha", 0.3),
            ("soluble_fibre", 2.0),
            ("insoluble_fibre", 3.0),
            ("chromium", 1.0),
            ("molybdenum", 2.0),
            ("chloride", 100.0),
        ] {
            assert!(food.nutrients.contains(&expected), "missing {expected:?}");
        }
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
