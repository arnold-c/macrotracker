//! Keep inference evidence distinct from displayed diary intake.
use tracker_db::summary::DailySummary;

fn known_amount(summary: &DailySummary, key: &str) -> Option<f64> {
    summary
        .nutrients
        .iter()
        .find(|(nutrient, _)| nutrient == key)
        .map(|(_, amount)| *amount)
}

/// The database's logged-day policy excludes today, empty and incomplete days.
pub(crate) fn model_intake_kcal(summary: &DailySummary) -> Option<f64> {
    summary
        .logged
        .then(|| known_amount(summary, "energy"))
        .flatten()
}

/// Views include today's entries, but not incomplete days or invented zeroes.
pub(crate) fn display_intake(summary: &DailySummary, key: &str) -> Option<f64> {
    if summary.incomplete || summary.entry_count == 0 {
        return None;
    }
    known_amount(summary, key)
}

#[cfg(test)]
mod tests {
    use super::{display_intake, model_intake_kcal};
    use tracker_db::summary::DailySummary;

    #[test]
    fn evidence_and_display_keep_distinct_completeness_policies() {
        for (count, logged, incomplete) in [
            (0, false, false),
            (0, false, true),
            (1, false, false),
            (1, false, true),
            (1, true, false),
        ] {
            let summary = DailySummary {
                entry_count: count,
                logged,
                incomplete,
                nutrients: if count == 0 {
                    vec![]
                } else {
                    vec![("energy".into(), 0.0)]
                },
            };
            assert_eq!(model_intake_kcal(&summary), logged.then_some(0.0));
            assert_eq!(
                display_intake(&summary, "energy"),
                (count > 0 && !incomplete).then_some(0.0)
            );
        }
    }

    #[test]
    fn unknown_is_not_zero_but_known_zero_is_retained() {
        let summary = DailySummary {
            entry_count: 1,
            logged: true,
            incomplete: false,
            nutrients: vec![("protein".into(), 0.0)],
        };
        assert_eq!(model_intake_kcal(&summary), None);
        assert_eq!(display_intake(&summary, "energy"), None);
        assert_eq!(display_intake(&summary, "protein"), Some(0.0));
    }
}
