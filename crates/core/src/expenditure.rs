//! Estimate daily expenditure from logged intake and trend-weight change.

const KCAL_PER_KG: f64 = 7700.0;

/// Mifflin–St Jeor uses a binary sex coefficient. Keep this distinct
/// from any broader profile identity field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormulaSex {
    Male,
    Female,
}

/// Cold-start expenditure from Mifflin–St Jeor and an activity multiplier.
/// Age is supplied at the check-in date, not stored as a fixed profile value.
pub fn formula_estimate(kg: f64, height_cm: f64, age_years: f64, sex: FormulaSex, activity_factor: f64) -> Option<f64> {
    if [kg, height_cm, age_years, activity_factor].iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return None;
    }
    let coefficient = match sex { FormulaSex::Male => 5.0, FormulaSex::Female => -161.0 };
    let basal = 10.0 * kg + 6.25 * height_cm - 5.0 * age_years + coefficient;
    let estimate = basal * activity_factor;
    (estimate.is_finite() && estimate > 0.0).then_some(estimate)
}

/// Smooth a new expenditure estimate against yesterday's estimate.
/// Alpha is the fraction assigned to today's estimate (0 < alpha <= 1).
pub fn smooth_estimate(previous: Option<f64>, current: f64, alpha: f64) -> Option<f64> {
    if !current.is_finite() || current <= 0.0 || !alpha.is_finite() || !(0.0 < alpha && alpha <= 1.0)
        || previous.is_some_and(|v| !v.is_finite() || v <= 0.0) {
        return None;
    }
    Some(previous.map_or(current, |old| old + alpha * (current - old)))
}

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

/// Daily smoothed data estimates; a day without enough complete intake
/// remains unknown rather than becoming zero. The last estimate is retained
/// for smoothing once observations resume, but gaps are not charted.
pub fn data_series(days: &[Day], window_days: i32, min_logged: usize, alpha: f64) -> Vec<Option<f64>> {
    let mut previous = None;
    days.iter().enumerate().map(|(index, today)| {
        let window_start = today.day - (window_days - 1);
        if days[..=index].iter().filter(|d| d.day >= window_start && d.intake_kcal.is_some()).count() < min_logged {
            return None;
        }
        let current = data_estimate(&days[..=index], window_days)?;
        previous = smooth_estimate(previous, current, alpha);
        previous
    }).collect()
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
    fn cold_start_formula_and_smoothing() {
        assert_eq!(formula_estimate(80.0, 180.0, 30.0, FormulaSex::Male, 1.0), Some(1780.0));
        assert_eq!(formula_estimate(80.0, 180.0, 30.0, FormulaSex::Female, 1.0), Some(1614.0));
        assert_eq!(formula_estimate(0.0, 180.0, 30.0, FormulaSex::Male, 1.0), None);
        assert_eq!(smooth_estimate(None, 2400.0, 0.25), Some(2400.0));
        assert_eq!(smooth_estimate(Some(2000.0), 2400.0, 0.25), Some(2100.0));
        assert_eq!(smooth_estimate(Some(2000.0), 2400.0, 0.0), None);
    }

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
    fn series_keeps_missing_days_unknown_until_enough_intake_exists() {
        let days = [
            Day { day: 0, trend_kg: 80.0, intake_kcal: Some(2000.0) },
            Day { day: 1, trend_kg: 80.0, intake_kcal: None },
            Day { day: 2, trend_kg: 80.0, intake_kcal: Some(2200.0) },
            Day { day: 3, trend_kg: 80.0, intake_kcal: None },
        ];
        let series = data_series(&days, 3, 2, 0.5);
        assert_eq!(series, [None, None, Some(2100.0), None]);
    }

    #[test]
    fn formula_fades_out_after_stabilisation() {
        assert_eq!(blend_estimate(2000.0, None, 14), Some(2000.0));
        assert_eq!(blend_estimate(2000.0, Some(2400.0), 7), Some(2200.0));
        assert_eq!(blend_estimate(2000.0, Some(2400.0), 14), Some(2400.0));
        assert_eq!(blend_estimate(2000.0, Some(2400.0), 30), Some(2400.0));
    }
}
