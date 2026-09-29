//! Body-weight units. Weight is always stored in kilograms; pounds are a
//! display preference.

const KG_PER_LB: f64 = 0.453_592_37;
const GRAMS_PER_OUNCE: f64 = 28.349_523_125;

/// Unit for an entered food amount. Millilitres require a known density;
/// volume must never be assumed equivalent to mass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodUnit {
    Gram,
    Ounce,
    Millilitre,
}

impl FoodUnit {
    /// Convert a food amount to grams. Density is in grams per millilitre
    /// and is required only for volume measurements.
    pub fn to_grams(self, amount: f64, density_g_per_ml: Option<f64>) -> Option<f64> {
        if !amount.is_finite() || amount < 0.0 {
            return None;
        }
        let grams = match self {
            Self::Gram => amount,
            Self::Ounce => amount * GRAMS_PER_OUNCE,
            Self::Millilitre => {
                let density = density_g_per_ml?;
                if !density.is_finite() || density <= 0.0 {
                    return None;
                }
                amount * density
            }
        };
        grams.is_finite().then_some(grams)
    }
}

/// The user's preferred unit for displaying and entering body weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeightUnit {
    #[default]
    Kilogram,
    Pound,
}

impl WeightUnit {
    /// Converts a value entered in this unit to kilograms.
    pub fn to_kg(self, value: f64) -> f64 {
        match self {
            Self::Kilogram => value,
            Self::Pound => value * KG_PER_LB,
        }
    }

    /// Converts kilograms to a value in this unit.
    pub fn from_kg(self, kg: f64) -> f64 {
        match self {
            Self::Kilogram => kg,
            Self::Pound => kg / KG_PER_LB,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
    }

    #[test]
    fn food_mass_and_volume_conversion() {
        assert_close(FoodUnit::Ounce.to_grams(2.0, None).unwrap(), 56.699_046_25);
        assert_eq!(FoodUnit::Gram.to_grams(50.0, None), Some(50.0));
        assert_eq!(
            FoodUnit::Millilitre.to_grams(250.0, Some(1.04)),
            Some(260.0)
        );
        assert_eq!(FoodUnit::Millilitre.to_grams(250.0, None), None);
        assert_eq!(FoodUnit::Millilitre.to_grams(250.0, Some(0.0)), None);
        assert_eq!(FoodUnit::Ounce.to_grams(-1.0, None), None);
    }

    #[test]
    fn kilograms_are_the_default() {
        assert_eq!(WeightUnit::default(), WeightUnit::Kilogram);
    }

    #[test]
    fn kilograms_pass_through() {
        assert_close(WeightUnit::Kilogram.to_kg(80.0), 80.0);
        assert_close(WeightUnit::Kilogram.from_kg(80.0), 80.0);
    }

    #[test]
    fn pounds_convert_to_kilograms() {
        assert_close(WeightUnit::Pound.to_kg(100.0), 45.359_237);
    }

    #[test]
    fn pounds_round_trip() {
        let kg = WeightUnit::Pound.to_kg(176.4);
        assert_close(WeightUnit::Pound.from_kg(kg), 176.4);
    }
}
