//! Estimate daily expenditure from logged intake and trend-weight change.

const KCAL_PER_KG: f64 = 7700.0;

/// A calendar day. `None` intake means unlogged, not zero.
#[derive(Debug, Clone, Copy)]
pub struct Day {
    pub day: i32,
    pub trend_kg: f64,
    pub intake_kcal: Option<f64>,
}

/// Data estimate over the trailing `window_days`, ending on the last day.
/// Requires trend weights spanning at least two days and one logged day.
/// The slope uses the trend at window endpoints; missing intake is excluded.
pub fn data_estimate(days: &[Day], window_days: i32) -> Option<f64> {
    if window_days < 2 || days.is_empty() || days.windows(2).any(|p| p[0].day >= p[1].day)
        || days.iter().any(|d| !d.trend_kg.is_finite() || d.trend_kg <= 0.0
            || d.intake_kcal.is_some_and(|v| !v.is_finite() || v < 0.0)) {
        return None;
    }
    let last = days.last()?;
    let start = last.day.checked_sub(window_days - 1)?;
    let window: Vec<_> = days.iter().filter(|d| d.day >= start).collect();
    let first = window.first()?;
    let span = last.day - first.day;
    if span < 1 { return None; }
    let (total, count) = window.iter().filter_map(|d| d.intake_kcal)
        .fold((0.0, 0), |(total, count), intake| (total + intake, count + 1));
    if count == 0 { return None; }
    let estimate = total / f64::from(count)
        - KCAL_PER_KG * (last.trend_kg - first.trend_kg) / f64::from(span);
    (estimate.is_finite() && estimate > 0.0).then_some(estimate)
}

/// Blend the formula seed toward the data estimate after up to 14
/// consecutive days with both logged intake and measured weight.
pub fn blend_estimate(formula_kcal: f64, data_kcal: Option<f64>, consecutive_days: u32) -> Option<f64> {
    if !formula_kcal.is_finite() || formula_kcal <= 0.0 { return None; }
    let Some(data) = data_kcal else { return Some(formula_kcal); };
    if !data.is_finite() || data <= 0.0 { return None; }
    let fraction = f64::from(consecutive_days.min(14)) / 14.0;
    Some(formula_kcal * (1.0 - fraction) + data * fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_intake_is_not_zero() {
        let days = [
            Day { day: 0, trend_kg: 80.0, intake_kcal: Some(2000.0) },
            Day { day: 1, trend_kg: 79.9, intake_kcal: None },
            Day { day: 2, trend_kg: 79.8, intake_kcal: Some(2200.0) },
        ];
        assert!((data_estimate(&days, 3).unwrap() - 2870.0).abs() < 1e-9);
        assert!(data_estimate(&days, 1).is_none());
    }

    #[test]
    fn formula_fades_out_after_stabilisation() {
        assert_eq!(blend_estimate(2000.0, None, 14), Some(2000.0));
        assert_eq!(blend_estimate(2000.0, Some(2400.0), 7), Some(2200.0));
        assert_eq!(blend_estimate(2000.0, Some(2400.0), 14), Some(2400.0));
        assert_eq!(blend_estimate(2000.0, Some(2400.0), 30), Some(2400.0));
    }
}
