//! Body-weight units. Weight is always stored in kilograms; pounds are a
//! display preference.

const KG_PER_LB: f64 = 0.453_592_37;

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
        assert!(
            (actual - expected).abs() < 1e-9,
            "{actual} != {expected}"
        );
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
