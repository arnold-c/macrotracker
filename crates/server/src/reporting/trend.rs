//! Shared causal fallback, with explicit per-view extension policy.
use super::ExpenditurePoint;
use chrono::NaiveDate;
use std::collections::BTreeMap;
use tracker_core::trend::{WeighIn, causal_trend_weights};

const FALLBACK_EWMA_ALPHA: f64 = 0.1;

#[derive(Clone, Copy)]
pub(crate) enum FallbackDate {
    ExactDay,
    /// The today summary holds the last observed trend beyond its last day.
    LatestObserved,
}

pub(crate) struct CausalFallback {
    pub(crate) points: BTreeMap<String, f64>,
    pub(crate) last_kg: Option<f64>,
}

/// Fill only missing model values. Invalid observations leave the model alone;
/// callers retain their existing error/empty-fallback policy.
/// Measurements must use day indices obtained from valid calendar dates.
pub(crate) fn fill_causal_trend(
    model: &mut [ExpenditurePoint],
    measurements: &[WeighIn],
    policy: FallbackDate,
) -> Option<CausalFallback> {
    let causal = causal_trend_weights(measurements, FALLBACK_EWMA_ALPHA)?;
    let last_kg = causal.last().map(|point| point.kg);
    let fallback: BTreeMap<_, _> = causal
        .into_iter()
        .map(|point| {
            (
                NaiveDate::from_num_days_from_ce_opt(point.day)
                    .expect("valid day")
                    .to_string(),
                point.kg,
            )
        })
        .collect();
    for point in model {
        if point.trend_kg.is_none() {
            point.trend_kg = match policy {
                FallbackDate::ExactDay => fallback.get(&point.date).copied(),
                FallbackDate::LatestObserved => last_kg,
            };
        }
    }
    Some(CausalFallback {
        points: fallback,
        last_kg,
    })
}

#[cfg(test)]
mod tests {
    use super::{FallbackDate, fill_causal_trend};
    use crate::reporting::ExpenditurePoint;
    use chrono::{Datelike, NaiveDate};
    use tracker_core::trend::WeighIn;

    fn point(date: &str, trend: Option<f64>) -> ExpenditurePoint {
        ExpenditurePoint {
            date: date.into(),
            trend_kg: trend,
            kcal: None,
            lower80: None,
            upper80: None,
            lower50: None,
            upper50: None,
            updated: false,
            intake_kcal: None,
            reference_kcal: None,
        }
    }
    fn weight(date: &str, kg: f64) -> WeighIn {
        WeighIn {
            day: NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .unwrap()
                .num_days_from_ce(),
            kg,
        }
    }

    #[test]
    fn preserves_model_and_distinct_extension_policies() {
        let weights = [weight("2026-01-01", 80.0), weight("2026-01-03", 82.0)];
        let mut exact = vec![
            point("2026-01-01", Some(79.0)),
            point("2026-01-02", None),
            point("2026-01-04", None),
        ];
        let fallback = fill_causal_trend(&mut exact, &weights, FallbackDate::ExactDay).unwrap();
        assert_eq!(fallback.points["2026-01-03"], 80.2);
        assert_eq!(exact[0].trend_kg, Some(79.0));
        assert_eq!(exact[1].trend_kg, Some(80.0));
        assert_eq!(exact[2].trend_kg, None);
        fill_causal_trend(&mut exact[2..], &weights, FallbackDate::LatestObserved);
        assert_eq!(exact[2].trend_kg, Some(80.2));
    }

    #[test]
    fn latest_uses_calendar_order_not_formatted_string_order() {
        let weights = [weight("9999-12-31", 80.0), weight("+10000-01-01", 82.0)];
        let mut model = vec![point("+10000-01-02", None)];
        let fallback =
            fill_causal_trend(&mut model, &weights, FallbackDate::LatestObserved).unwrap();
        assert_eq!(fallback.last_kg, Some(80.2));
        assert_eq!(model[0].trend_kg, Some(80.2));
    }

    #[test]
    fn invalid_or_empty_fallback_does_not_erase_model() {
        let mut model = vec![point("2026-01-01", Some(79.0)), point("2026-01-02", None)];
        assert!(
            fill_causal_trend(
                &mut model,
                &[weight("2026-01-01", f64::NAN)],
                FallbackDate::ExactDay
            )
            .is_none()
        );
        assert_eq!(model[0].trend_kg, Some(79.0));
        assert_eq!(model[1].trend_kg, None);
        assert!(
            fill_causal_trend(&mut model, &[], FallbackDate::LatestObserved)
                .unwrap()
                .points
                .is_empty()
        );
        assert_eq!(model[0].trend_kg, Some(79.0));
        assert_eq!(model[1].trend_kg, None);
    }
}
