//! Bayesian daily expenditure estimate from intake and weight change.

const KCAL_PER_KG: f64 = 7700.0;
/// Central 80% of a standard normal distribution.
const Z80: f64 = 1.2815515655446004;
/// Daily drift of expenditure (kcal/day, per sqrt(day)); gaps increase uncertainty.
const DRIFT_SD: f64 = 25.0;
/// Uncertainty of a daily energy-balance observation, including water weight,
/// food-log error and the correlation introduced by smoothing the weight.
/// Intervals are conditional on this assumed noise, not empirically calibrated.
const OBSERVATION_SD: f64 = 900.0;

/// Mifflin–St Jeor uses a binary sex coefficient. Keep this distinct
/// from any broader profile identity field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormulaSex {
    Male,
    Female,
}

pub fn formula_estimate(
    kg: f64,
    height_cm: f64,
    age_years: f64,
    sex: FormulaSex,
    activity_factor: f64,
) -> Option<f64> {
    if [kg, height_cm, age_years, activity_factor]
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.0)
    {
        return None;
    }
    let coefficient = match sex {
        FormulaSex::Male => 5.0,
        FormulaSex::Female => -161.0,
    };
    let basal = 10.0 * kg + 6.25 * height_cm - 5.0 * age_years + coefficient;
    let estimate = basal * activity_factor;
    (estimate.is_finite() && estimate > 0.0).then_some(estimate)
}

/// Default prior uncertainty: an intentionally broad 20% of the formula mean.
pub fn formula_prior(estimate: f64) -> Option<Prior> {
    Prior::new(estimate, estimate * 0.2)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prior {
    pub mean: f64,
    pub sd: f64,
}
impl Prior {
    pub fn new(mean: f64, sd: f64) -> Option<Self> {
        (mean.is_finite() && mean > 0.0 && sd.is_finite() && sd > 0.0).then_some(Self { mean, sd })
    }
    pub fn interval80(self) -> (f64, f64) {
        (self.mean - Z80 * self.sd, self.mean + Z80 * self.sd)
    }
}

/// A calendar day. `None` intake is missing, never zero. `measured` is
/// false for interpolated trend days; only measured days can provide weight evidence.
#[derive(Debug, Clone, Copy)]
pub struct Day {
    pub day: i32,
    pub trend_kg: f64,
    pub intake_kcal: Option<f64>,
    pub measured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub mean: f64,
    pub sd: f64,
    pub lower80: f64,
    pub upper80: f64,
    /// False for a prior or a carried-forward mean (uncertainty still grows).
    pub updated: bool,
}

/// Sequential normal-normal updates. A data point requires complete energy
/// intake and measured weigh-ins on this day and the previous day. We only
/// start assimilating evidence once 10 such points exist in the past 14 days;
/// earlier eligible observations are then assimilated exactly once. The
/// weight trend attenuates day-to-day water noise; `OBSERVATION_SD` accounts
/// for remaining noise. No MacroFactor expenditure is used.
///
/// On missing/sparse days the posterior mean is carried forward while its
/// variance grows under a Gaussian random walk. All computation is causal:
/// historical points never use subsequent weigh-ins or intakes.
pub fn infer(days: &[Day], prior: Prior) -> Option<Vec<Estimate>> {
    Prior::new(prior.mean, prior.sd)?;
    if days.windows(2).any(|pair| pair[0].day >= pair[1].day)
        || days.iter().any(|d| {
            !d.trend_kg.is_finite()
                || d.trend_kg <= 0.0
                || d.intake_kcal.is_some_and(|v| !v.is_finite() || v < 0.0)
        })
    {
        return None;
    }
    let mut mean = prior.mean;
    let mut variance = prior.sd * prior.sd;
    let mut assimilated = 0;
    let mut has_updated = false;
    let mut result = Vec::with_capacity(days.len());
    for (index, day) in days.iter().enumerate() {
        if index > 0 {
            variance += DRIFT_SD * DRIFT_SD * f64::from(day.day - days[index - 1].day);
        }
        let eligible = |i: usize| -> bool {
            i > 0
                && days[i].day == days[i - 1].day + 1
                && days[i].measured
                && days[i - 1].measured
                && days[i].intake_kcal.is_some()
        };
        let count = (0..=index)
            .filter(|&i| days[i].day >= day.day - 13 && eligible(i))
            .count();
        let mut updated = false;
        if count >= 10 {
            for i in assimilated..=index {
                if !eligible(i) {
                    continue;
                }
                let observation = days[i].intake_kcal.unwrap()
                    - KCAL_PER_KG * (days[i].trend_kg - days[i - 1].trend_kg);
                let gain = variance / (variance + OBSERVATION_SD * OBSERVATION_SD);
                mean += gain * (observation - mean);
                variance *= 1.0 - gain;
                updated = true;
            }
            assimilated = index + 1;
            has_updated |= updated;
        } else if has_updated {
            // Evidence from a sparse gap is not replayed later as if it
            // were fresh once the rolling eligibility threshold recovers.
            assimilated = index + 1;
        }
        let sd = variance.sqrt();
        if !mean.is_finite() || !sd.is_finite() {
            return None;
        }
        result.push(Estimate {
            mean,
            sd,
            lower80: mean - Z80 * sd,
            upper80: mean + Z80 * sd,
            updated,
        });
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_formula_and_interval() {
        assert_eq!(
            formula_estimate(80.0, 180.0, 30.0, FormulaSex::Male, 1.0),
            Some(1780.0)
        );
        assert_eq!(
            formula_estimate(80.0, 180.0, 30.0, FormulaSex::Female, 1.0),
            Some(1614.0)
        );
        assert_eq!(
            formula_estimate(0.0, 180.0, 30.0, FormulaSex::Male, 1.0),
            None
        );
        let prior = formula_prior(2000.0).unwrap();
        assert!((prior.interval80().0 - (2000.0 - Z80 * 400.0)).abs() < 1e-9);
        assert!(Prior::new(2000.0, 0.0).is_none());
    }

    #[test]
    fn waits_for_ten_pairs_then_updates_and_carries_without_looking_ahead() {
        let prior = Prior::new(2000.0, 400.0).unwrap();
        let mut days: Vec<_> = (0..11)
            .map(|day| Day {
                day,
                trend_kg: 80.0,
                intake_kcal: Some(2400.0),
                measured: true,
            })
            .collect();
        let first = infer(&days, prior).unwrap();
        assert!(first[..10].iter().all(|p| p.mean == 2000.0 && !p.updated));
        assert!(first[10].updated && first[10].mean > 2000.0 && first[10].mean < 2400.0);
        assert!(first[10].sd < first[9].sd);
        let yesterday = first[10];
        days.push(Day {
            day: 11,
            trend_kg: 80.0,
            intake_kcal: None,
            measured: false,
        });
        let gap = infer(&days, prior).unwrap()[11];
        assert!(!gap.updated && gap.mean == yesterday.mean && gap.sd > yesterday.sd);
        assert_eq!(infer(&days[..11], prior).unwrap(), first);
    }

    #[test]
    fn sparse_evidence_never_counts_interpolated_weights_or_missing_intake() {
        let days: Vec<_> = (0..20)
            .map(|day| Day {
                day,
                trend_kg: 80.0,
                intake_kcal: Some(2400.0),
                measured: day % 2 == 0,
            })
            .collect();
        assert!(
            infer(&days, Prior::new(2000.0, 300.0).unwrap())
                .unwrap()
                .iter()
                .all(|p| !p.updated && p.mean == 2000.0)
        );
    }
}
