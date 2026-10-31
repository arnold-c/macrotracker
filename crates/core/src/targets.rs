//! Weekly calorie and macro targets from expenditure and goal rate.

const KCAL_PER_KG: f64 = 7700.0;

/// Configurable grams per kilogram of trend weight.
#[derive(Debug, Clone, Copy)]
pub struct MacroStrategy {
    pub protein_g_per_kg: f64,
    pub fat_g_per_kg: f64,
    pub minimum_fat_calorie_fraction: f64,
}

impl Default for MacroStrategy {
    fn default() -> Self {
        Self {
            protein_g_per_kg: 1.5,
            fat_g_per_kg: 0.8,
            minimum_fat_calorie_fraction: 0.2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Targets {
    pub calories: f64,
    pub protein_g: f64,
    pub fat_g: f64,
    pub carbohydrate_g: f64,
    pub fibre_g: f64,
}

/// `rate_kg_per_week` is signed: negative for loss, positive for gain.
/// Reject impossible targets rather than silently producing negative carbs.
pub fn weekly_targets(
    expenditure_kcal: f64,
    rate_kg_per_week: f64,
    trend_kg: f64,
    strategy: MacroStrategy,
) -> Option<Targets> {
    let inputs = [
        expenditure_kcal,
        rate_kg_per_week,
        trend_kg,
        strategy.protein_g_per_kg,
        strategy.fat_g_per_kg,
        strategy.minimum_fat_calorie_fraction,
    ];
    if inputs.iter().any(|x| !x.is_finite())
        || expenditure_kcal <= 0.0
        || trend_kg <= 0.0
        || strategy.protein_g_per_kg < 0.0
        || strategy.fat_g_per_kg < 0.0
        || !(0.0..=1.0).contains(&strategy.minimum_fat_calorie_fraction)
    {
        return None;
    }
    let calories = expenditure_kcal + rate_kg_per_week * KCAL_PER_KG / 7.0;
    let protein_g = strategy.protein_g_per_kg * trend_kg;
    let fat_g = (strategy.fat_g_per_kg * trend_kg)
        .max(calories * strategy.minimum_fat_calorie_fraction / 9.0);
    let carbohydrate_g = (calories - protein_g * 4.0 - fat_g * 9.0) / 4.0;
    if !carbohydrate_g.is_finite() || carbohydrate_g < 0.0 || calories <= 0.0 {
        return None;
    }
    Some(Targets {
        calories,
        protein_g,
        fat_g,
        carbohydrate_g,
        fibre_g: fibre_target(calories),
    })
}

/// Daily fibre target: 14 g per 1000 kcal.
pub fn fibre_target(calories: f64) -> f64 {
    calories * 14.0 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintenance_and_loss() {
        let maintain = weekly_targets(2500.0, 0.0, 80.0, MacroStrategy::default()).unwrap();
        assert_eq!(maintain.protein_g, 120.0);
        assert_eq!(maintain.fat_g, 64.0);
        assert_eq!(maintain.carbohydrate_g, 361.0);
        assert_eq!(maintain.fibre_g, 35.0);
        let loss = weekly_targets(2500.0, -0.5, 80.0, MacroStrategy::default()).unwrap();
        assert_eq!(loss.calories, 1950.0);
        assert!(loss.fat_g >= loss.calories * 0.2 / 9.0);
    }

    #[test]
    fn rejects_unachievable_targets() {
        assert!(weekly_targets(1000.0, -1.0, 80.0, MacroStrategy::default()).is_none());
        assert!(weekly_targets(f64::NAN, 0.0, 80.0, MacroStrategy::default()).is_none());
        assert!(weekly_targets(2000.0, 0.0, 0.0, MacroStrategy::default()).is_none());
    }
}
