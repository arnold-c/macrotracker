//! Classifying named portions and scaling nutrient profiles.

use std::collections::BTreeMap;

/// Nutrient amounts per 100 g, keyed by the nutrient registry's stable keys.
/// Missing keys mean unknown, not zero.
pub type NutrientProfile = BTreeMap<String, f64>;

/// Scale known nutrient amounts to an eaten mass in grams.
/// Returns `None` for invalid masses; unknown nutrients remain absent.
pub fn nutrients_for_grams(profile: &NutrientProfile, grams: f64) -> Option<NutrientProfile> {
    if !grams.is_finite() || grams < 0.0 {
        return None;
    }
    Some(
        profile
            .iter()
            .map(|(key, amount)| (key.clone(), amount * grams / 100.0))
            .collect(),
    )
}

/// Convert a number of named portions to grams, validating both inputs.
pub fn portion_grams(grams_per_portion: f64, quantity: f64) -> Option<f64> {
    if !grams_per_portion.is_finite()
        || grams_per_portion <= 0.0
        || !quantity.is_finite()
        || quantity < 0.0
    {
        return None;
    }
    let grams = grams_per_portion * quantity;
    grams.is_finite().then_some(grams)
}

/// Whether free-text serving size explicitly uses millilitres.
/// Without a known food density, a numeric mL quantity is not grams.
pub fn mentions_millilitres(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .any(|word| {
            let lower = word.to_ascii_lowercase();
            lower == "ml"
                || lower.strip_suffix("ml").is_some_and(|prefix| {
                    !prefix.is_empty() && prefix.bytes().all(|b| b.is_ascii_digit())
                })
        })
}

/// What a portion's name says about it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PortionKind {
    /// "1 medium", "1 slice", "1 cracker" — what people actually eat.
    Household,
    /// "250 ml slices": a volume in millilitres.
    Volume { ml: f64 },
    /// "140 g": just a weight, redundant because grams are always offered.
    Mass,
}

/// Plausible food densities in g/mL (puffed cereal to syrup, with slack).
const DENSITY_RANGE: std::ops::RangeInclusive<f64> = 0.05..=2.0;

impl PortionKind {
    /// Classifies a name by its leading amount and unit.
    pub fn of(name: &str) -> Self {
        let mut words = name.split_whitespace();
        let amount = words.next().and_then(|w| w.parse::<f64>().ok());
        let unit = words.next().map(str::to_lowercase);
        match (amount, unit.as_deref()) {
            (Some(ml), Some("ml")) => Self::Volume { ml },
            (Some(_), Some("g")) if words.next().is_none() => Self::Mass,
            _ => Self::Household,
        }
    }
}

/// Whether a portion is worth offering: not a bare weight, and not a
/// volume with an impossible density (a known CNF data error).
pub fn is_useful(name: &str, grams: f64) -> bool {
    match PortionKind::of(name) {
        PortionKind::Mass => false,
        PortionKind::Volume { ml } => ml > 0.0 && DENSITY_RANGE.contains(&(grams / ml)),
        PortionKind::Household => grams > 0.0,
    }
}

/// Sort key: household portions first, then volumes; stable otherwise.
pub fn display_rank(name: &str) -> u8 {
    match PortionKind::of(name) {
        PortionKind::Household => 0,
        PortionKind::Volume { .. } => 1,
        PortionKind::Mass => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_a_named_portion_without_inventing_missing_nutrients() {
        let profile = NutrientProfile::from([("energy".into(), 89.0), ("potassium".into(), 358.0)]);
        let grams = portion_grams(118.0, 1.5).unwrap();
        let eaten = nutrients_for_grams(&profile, grams).unwrap();
        assert!((eaten["energy"] - 157.53).abs() < 1e-9);
        assert!((eaten["potassium"] - 633.66).abs() < 1e-9);
        assert!(!eaten.contains_key("sodium"));
    }

    #[test]
    fn rejects_invalid_amounts() {
        assert_eq!(portion_grams(0.0, 1.0), None);
        assert_eq!(portion_grams(100.0, -1.0), None);
        assert_eq!(portion_grams(f64::INFINITY, 1.0), None);
        assert_eq!(portion_grams(f64::MAX, 2.0), None);
        assert_eq!(nutrients_for_grams(&NutrientProfile::new(), f64::NAN), None);
    }

    #[test]
    fn recognizes_millilitres_in_label_servings() {
        assert!(mentions_millilitres("15 ml"));
        assert!(mentions_millilitres("1 tbsp (15mL)"));
        assert!(!mentions_millilitres("1 medium"));
        assert!(!mentions_millilitres("150 g"));
    }

    #[test]
    fn classifies_names() {
        assert_eq!(
            PortionKind::of("1 medium (18cm to 20cm long)"),
            PortionKind::Household
        );
        assert_eq!(
            PortionKind::of("250 ml slices"),
            PortionKind::Volume { ml: 250.0 }
        );
        assert_eq!(PortionKind::of("140 g"), PortionKind::Mass);
        assert_eq!(
            PortionKind::of("1 slice = food guide portion"),
            PortionKind::Household
        );
        assert_eq!(PortionKind::of("30 g cereal"), PortionKind::Household);
    }

    #[test]
    fn drops_bare_weights_and_impossible_densities() {
        assert!(!is_useful("140 g", 140.0));
        assert!(!is_useful("100 ml", 1.0101), "CNF yogurt error");
        assert!(is_useful("100 ml", 101.01));
        assert!(is_useful("1 medium", 118.0));
    }

    #[test]
    fn ranks_household_before_volume() {
        let mut names = ["250 ml slices", "1 medium", "100 ml mashed", "1 small"];
        names.sort_by_key(|name| display_rank(name));
        assert_eq!(
            names,
            ["1 medium", "1 small", "250 ml slices", "100 ml mashed"]
        );
    }
}
