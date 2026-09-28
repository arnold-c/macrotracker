//! The nutrient registry: every nutrient the app knows about.
//!
//! Covers all mandatory and optional fields of the US and Canadian
//! Nutrition Facts labels plus the extra fields MacroFactor exports.
//! `number` is the legacy USDA nutrient number, which both the Canadian
//! Nutrient File (`Nutrient_Code`) and FoodData Central (`nutrient_nbr`)
//! use, so one mapping serves both sources.

/// The unit a nutrient amount is measured in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NutrientUnit {
    Kilocalorie,
    Gram,
    Milligram,
    Microgram,
}

impl NutrientUnit {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Kilocalorie => "kcal",
            Self::Gram => "g",
            Self::Milligram => "mg",
            Self::Microgram => "µg",
        }
    }
}

/// A nutrient the app can store and display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nutrient {
    /// Stable identifier used in storage and the API.
    pub key: &'static str,
    pub name: &'static str,
    pub unit: NutrientUnit,
    /// Legacy USDA nutrient number shared by CNF and FDC, if any.
    pub number: Option<u16>,
}

const fn n(key: &'static str, name: &'static str, unit: NutrientUnit, number: u16) -> Nutrient {
    Nutrient {
        key,
        name,
        unit,
        number: Some(number),
    }
}

const fn unnumbered(key: &'static str, name: &'static str, unit: NutrientUnit) -> Nutrient {
    Nutrient {
        key,
        name,
        unit,
        number: None,
    }
}

use NutrientUnit::{Gram as G, Kilocalorie as Kcal, Microgram as Ug, Milligram as Mg};

/// All nutrients, in label display order.
pub const NUTRIENTS: &[Nutrient] = &[
    n("energy", "Calories", Kcal, 208),
    n("fat", "Fat", G, 204),
    n("saturated_fat", "Saturated fat", G, 606),
    n("trans_fat", "Trans fat", G, 605),
    n("monounsaturated_fat", "Monounsaturated fat", G, 645),
    n("polyunsaturated_fat", "Polyunsaturated fat", G, 646),
    unnumbered("omega_3", "Omega-3", G),
    n("omega_3_ala", "Omega-3 ALA", G, 851),
    n("omega_3_epa", "Omega-3 EPA", G, 629),
    n("omega_3_dha", "Omega-3 DHA", G, 621),
    unnumbered("omega_6", "Omega-6", G),
    n("cholesterol", "Cholesterol", Mg, 601),
    n("carbohydrate", "Carbohydrate", G, 205),
    n("fibre", "Fibre", G, 291),
    n("soluble_fibre", "Soluble fibre", G, 295),
    n("insoluble_fibre", "Insoluble fibre", G, 297),
    n("sugars", "Sugars", G, 269),
    n("added_sugars", "Added sugars", G, 539),
    unnumbered("sugar_alcohols", "Sugar alcohols", G),
    n("starch", "Starch", G, 209),
    n("protein", "Protein", G, 203),
    n("alcohol", "Alcohol", G, 221),
    n("water", "Water", G, 255),
    n("caffeine", "Caffeine", Mg, 262),
    n("sodium", "Sodium", Mg, 307),
    n("potassium", "Potassium", Mg, 306),
    n("calcium", "Calcium", Mg, 301),
    n("iron", "Iron", Mg, 303),
    n("magnesium", "Magnesium", Mg, 304),
    n("phosphorus", "Phosphorus", Mg, 305),
    n("zinc", "Zinc", Mg, 309),
    n("copper", "Copper", Mg, 312),
    n("manganese", "Manganese", Mg, 315),
    n("selenium", "Selenium", Ug, 317),
    unnumbered("iodide", "Iodide", Ug),
    unnumbered("chromium", "Chromium", Ug),
    unnumbered("molybdenum", "Molybdenum", Ug),
    unnumbered("chloride", "Chloride", Mg),
    n("vitamin_a", "Vitamin A", Ug, 320),
    n("vitamin_c", "Vitamin C", Mg, 401),
    n("vitamin_d", "Vitamin D", Ug, 328),
    n("vitamin_e", "Vitamin E", Mg, 323),
    n("vitamin_k", "Vitamin K", Ug, 430),
    n("thiamin", "Thiamin (B1)", Mg, 404),
    n("riboflavin", "Riboflavin (B2)", Mg, 405),
    n("niacin", "Niacin (B3)", Mg, 406),
    n("pantothenic_acid", "Pantothenic acid (B5)", Mg, 410),
    n("vitamin_b6", "Vitamin B6", Mg, 415),
    n("biotin", "Biotin (B7)", Ug, 416),
    n("folate", "Folate", Ug, 417),
    n("vitamin_b12", "Vitamin B12", Ug, 418),
    n("choline", "Choline", Mg, 421),
    n("tryptophan", "Tryptophan", G, 501),
    n("threonine", "Threonine", G, 502),
    n("isoleucine", "Isoleucine", G, 503),
    n("leucine", "Leucine", G, 504),
    n("lysine", "Lysine", G, 505),
    n("methionine", "Methionine", G, 506),
    n("cystine", "Cystine", G, 507),
    n("phenylalanine", "Phenylalanine", G, 508),
    n("tyrosine", "Tyrosine", G, 509),
    n("valine", "Valine", G, 510),
    n("histidine", "Histidine", G, 512),
];

/// Looks up a nutrient by its stable key.
pub fn by_key(key: &str) -> Option<&'static Nutrient> {
    NUTRIENTS.iter().find(|nutrient| nutrient.key == key)
}

/// Looks up a nutrient by its legacy USDA / CNF nutrient number.
pub fn by_number(number: u16) -> Option<&'static Nutrient> {
    NUTRIENTS
        .iter()
        .find(|nutrient| nutrient.number == Some(number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn keys_are_unique() {
        let keys: HashSet<_> = NUTRIENTS.iter().map(|n| n.key).collect();
        assert_eq!(keys.len(), NUTRIENTS.len());
    }

    #[test]
    fn numbers_are_unique() {
        let numbers: Vec<_> = NUTRIENTS.iter().filter_map(|n| n.number).collect();
        let unique: HashSet<_> = numbers.iter().collect();
        assert_eq!(unique.len(), numbers.len());
    }

    #[test]
    fn looks_up_by_key_and_number() {
        assert_eq!(by_key("protein").unwrap().number, Some(203));
        assert_eq!(by_number(208).unwrap().key, "energy");
        assert!(by_number(1).is_none());
    }

    #[test]
    fn covers_canadian_core_label_nutrients() {
        let core = [
            "energy",
            "fat",
            "saturated_fat",
            "trans_fat",
            "carbohydrate",
            "fibre",
            "sugars",
            "protein",
            "cholesterol",
            "sodium",
            "potassium",
            "calcium",
            "iron",
        ];
        assert!(core.iter().all(|key| by_key(key).is_some()));
    }

    #[test]
    fn covers_us_mandatory_label_nutrients() {
        let mandatory = ["added_sugars", "vitamin_d"];
        assert!(mandatory.iter().all(|key| by_key(key).is_some()));
    }
}
