//! Derive a recipe's nutrient profile from ingredients and cooked yield.

use crate::portions::{NutrientProfile, nutrients_for_grams};

/// An ingredient's profile and the mass used in the recipe.
pub struct Ingredient<'a> {
    pub profile: &'a NutrientProfile,
    pub grams: f64,
}

/// Nutrients per 100 g of cooked recipe. A nutrient is known only when
/// every ingredient supplies it, except fibre and sugars: these optional
/// macros contribute zero when absent. The UI requires all four main macros
/// before displaying totals; incomplete recipes can still be saved for repair.
pub fn derive_profile(
    ingredients: &[Ingredient<'_>],
    cooked_grams: f64,
) -> Option<NutrientProfile> {
    if ingredients.is_empty() || !cooked_grams.is_finite() || cooked_grams <= 0.0 {
        return None;
    }

    let mut total = nutrients_for_grams(ingredients[0].profile, ingredients[0].grams)?;
    for ingredient in &ingredients[1..] {
        let amounts = nutrients_for_grams(ingredient.profile, ingredient.grams)?;
        total.retain(|key, value| {
            if let Some(amount) = amounts.get(key) {
                *value += amount;
                true
            } else {
                false
            }
        });
    }
    for key in ["fibre", "sugars"] {
        let amount = ingredients
            .iter()
            .map(|ingredient| {
                ingredient.profile.get(key).copied().unwrap_or(0.0) * ingredient.grams / 100.0
            })
            .sum();
        total.insert(key.into(), amount);
    }
    let scale = 100.0 / cooked_grams;
    Some(
        total
            .into_iter()
            .map(|(key, value)| (key, value * scale))
            .collect(),
    )
}

/// Mass of one serving when the recipe has a known cooked yield.
pub fn serving_grams(cooked_grams: f64, servings: f64) -> Option<f64> {
    if !cooked_grams.is_finite() || cooked_grams <= 0.0 || !servings.is_finite() || servings <= 0.0
    {
        return None;
    }
    Some(cooked_grams / servings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooked_yield_and_missing_nutrients() {
        let a = NutrientProfile::from([("energy".into(), 200.0), ("sodium".into(), 50.0)]);
        let b = NutrientProfile::from([("energy".into(), 100.0)]);
        let result = derive_profile(
            &[
                Ingredient {
                    profile: &a,
                    grams: 200.0,
                },
                Ingredient {
                    profile: &b,
                    grams: 100.0,
                },
            ],
            250.0,
        )
        .unwrap();
        assert_eq!(result.get("energy"), Some(&200.0));
        assert!(!result.contains_key("sodium"));
        assert_eq!(result.get("fibre"), Some(&0.0));
        assert_eq!(result.get("sugars"), Some(&0.0));
        assert_eq!(serving_grams(250.0, 2.0), Some(125.0));
    }

    #[test]
    fn optional_macros_sum_reported_amounts_and_default_missing_to_zero() {
        let a = NutrientProfile::from([("fibre".into(), 5.0)]);
        let b = NutrientProfile::from([("sugars".into(), 10.0)]);
        let profile = derive_profile(
            &[
                Ingredient {
                    profile: &a,
                    grams: 200.0,
                },
                Ingredient {
                    profile: &b,
                    grams: 100.0,
                },
            ],
            250.0,
        )
        .unwrap();
        assert_eq!(profile.get("fibre"), Some(&4.0));
        assert_eq!(profile.get("sugars"), Some(&4.0));
        assert!(!profile.contains_key("energy"));
    }

    #[test]
    fn rejects_invalid_yields_and_ingredient_masses() {
        let profile = NutrientProfile::new();
        assert!(derive_profile(&[], 100.0).is_none());
        assert!(
            derive_profile(
                &[Ingredient {
                    profile: &profile,
                    grams: -1.0
                }],
                100.0
            )
            .is_none()
        );
        assert!(
            derive_profile(
                &[Ingredient {
                    profile: &profile,
                    grams: 1.0
                }],
                0.0
            )
            .is_none()
        );
        assert_eq!(serving_grams(100.0, 0.0), None);
    }
}
