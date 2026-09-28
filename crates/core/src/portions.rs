//! Classifying and cleaning named portions from reference databases.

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
    fn classifies_names() {
        assert_eq!(PortionKind::of("1 medium (18cm to 20cm long)"), PortionKind::Household);
        assert_eq!(PortionKind::of("250 ml slices"), PortionKind::Volume { ml: 250.0 });
        assert_eq!(PortionKind::of("140 g"), PortionKind::Mass);
        assert_eq!(PortionKind::of("1 slice = food guide portion"), PortionKind::Household);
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
        assert_eq!(names, ["1 medium", "1 small", "250 ml slices", "100 ml mashed"]);
    }
}
