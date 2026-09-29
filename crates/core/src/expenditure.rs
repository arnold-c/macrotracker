//! Causal linear-Gaussian model of tissue weight, water weight and expenditure.

const KCAL_PER_KG: f64 = 7700.0;
const Z80: f64 = 1.2815515655446004;
const Z50: f64 = 0.6744897501960817;
// Initial and process noise are provisional assumptions, not calibrated intervals.
const INITIAL_TISSUE_SD: f64 = 0.5;
const INITIAL_WATER_SD: f64 = 0.5;
const TISSUE_DRIFT_SD: f64 = 0.03;
const WATER_DRIFT_SD: f64 = 0.25;
const WATER_PERSISTENCE: f64 = 0.8;
const EXPENDITURE_DRIFT_SD: f64 = 25.0;
const SCALE_SD: f64 = 0.1;
const INTAKE_SD: f64 = 200.0;
const UNKNOWN_INTAKE_TISSUE_SD: f64 = 0.15;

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

/// Raw scale weight (averaged for multiple weigh-ins on one day), and
/// intake from a complete food log. `None` intake is unknown, never zero.
#[derive(Debug, Clone, Copy)]
pub struct Day {
    pub day: i32,
    pub weight_kg: Option<f64>,
    pub intake_kcal: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub mean: f64,
    pub sd: f64,
    pub lower50: f64,
    pub upper50: f64,
    pub lower80: f64,
    pub upper80: f64,
    pub tissue_kg: f64,
    /// True only when a scale measurement updates expenditure.
    pub updated: bool,
}

/// State [tissue kg, water kg, expenditure kcal/day]. Tissue evolves by
/// (intake - expenditure) / 7700 when intake is known; water is AR(1);
/// expenditure follows a random walk. Scale weight observes tissue + water.
/// The Kalman covariance includes correlations between these three states.
struct Filter {
    mean: [f64; 3],
    cov: [[f64; 3]; 3],
}
impl Filter {
    fn new(kg: f64, prior: Prior) -> Self {
        Self {
            mean: [kg, 0.0, prior.mean],
            cov: [
                [INITIAL_TISSUE_SD.powi(2), 0.0, 0.0],
                [0.0, INITIAL_WATER_SD.powi(2), 0.0],
                [0.0, 0.0, prior.sd.powi(2)],
            ],
        }
    }

    fn predict(&mut self, intake: Option<f64>) {
        let coupling = if intake.is_some() {
            -1.0 / KCAL_PER_KG
        } else {
            0.0
        };
        if let Some(kcal) = intake {
            self.mean[0] += (kcal - self.mean[2]) / KCAL_PER_KG;
        }
        self.mean[1] *= WATER_PERSISTENCE;
        // Without an intake log, later weights cannot identify expenditure
        // over this interval; drop earlier weight/expenditure correlations.
        if intake.is_none() {
            self.cov[0][2] = 0.0;
            self.cov[2][0] = 0.0;
            self.cov[1][2] = 0.0;
            self.cov[2][1] = 0.0;
        }
        let f = [
            [1.0, 0.0, coupling],
            [0.0, WATER_PERSISTENCE, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let mut next = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                for k in 0..3 {
                    for l in 0..3 {
                        next[i][j] += f[i][k] * self.cov[k][l] * f[j][l];
                    }
                }
            }
        }
        next[0][0] += TISSUE_DRIFT_SD.powi(2)
            + if intake.is_some() {
                (INTAKE_SD / KCAL_PER_KG).powi(2)
            } else {
                UNKNOWN_INTAKE_TISSUE_SD.powi(2)
            };
        next[1][1] += WATER_DRIFT_SD.powi(2);
        next[2][2] += EXPENDITURE_DRIFT_SD.powi(2);
        self.cov = next;
    }

    fn observe(&mut self, kg: f64, update_expenditure: bool) {
        let hp = std::array::from_fn::<_, 3, _>(|i| self.cov[0][i] + self.cov[1][i]);
        let s = hp[0] + hp[1] + SCALE_SD.powi(2);
        let mut gain: [f64; 3] = std::array::from_fn(|i| hp[i] / s);
        if !update_expenditure {
            gain[2] = 0.0;
        }
        let error = kg - self.mean[0] - self.mean[1];
        for i in 0..3 {
            self.mean[i] += gain[i] * error;
        }
        // Joseph update, valid even with the expenditure gain constrained to
        // zero when there is insufficient joint intake/weight evidence.
        for i in 0..3 {
            for j in 0..3 {
                self.cov[i][j] += -gain[i] * hp[j] - hp[i] * gain[j] + gain[i] * s * gain[j];
            }
        }
    }

    fn estimate(&self, updated: bool) -> Option<Estimate> {
        let sd = self.cov[2][2].max(0.0).sqrt();
        let mean = self.mean[2];
        (mean.is_finite() && mean > 0.0 && sd.is_finite() && self.mean[0].is_finite()).then_some(
            Estimate {
                mean,
                sd,
                lower50: mean - Z50 * sd,
                upper50: mean + Z50 * sd,
                lower80: mean - Z80 * sd,
                upper80: mean + Z80 * sd,
                tissue_kg: self.mean[0],
                updated,
            },
        )
    }
}

/// Start expenditure updates once 10 days in 14 have both a complete intake
/// and a measured weight. Before that, the prior mean is held. On first
/// eligibility, previously observed days are assimilated once to seed the
/// current state; historic output still reflects knowledge available then.
/// Sparse intervals hold the expenditure mean while uncertainty grows.
/// No exported expenditure is used by this model.
pub fn infer(days: &[Day], prior: Prior, initial_kg: f64) -> Option<Vec<Estimate>> {
    Prior::new(prior.mean, prior.sd)?;
    if !initial_kg.is_finite() || initial_kg <= 0.0 {
        return None;
    }
    if days.windows(2).any(|pair| pair[0].day >= pair[1].day)
        || days.iter().any(|d| {
            d.weight_kg.is_some_and(|w| !w.is_finite() || w <= 0.0)
                || d.intake_kcal.is_some_and(|v| !v.is_finite() || v < 0.0)
        })
    {
        return None;
    }
    let mut filter = Filter::new(initial_kg, prior);
    let mut active = false;
    let mut result = Vec::with_capacity(days.len());
    for (i, day) in days.iter().enumerate() {
        let ready = days[..=i]
            .iter()
            .filter(|d| d.day >= day.day - 13 && d.weight_kg.is_some() && d.intake_kcal.is_some())
            .count()
            >= 10;
        if ready && !active {
            filter = Filter::new(initial_kg, prior);
            // Reprocess only history prior to today. This is a one-off
            // activation; observations are never counted twice afterward.
            for (index, earlier) in days[..i].iter().enumerate() {
                if index > 0 {
                    for _ in days[index - 1].day + 1..earlier.day {
                        filter.predict(None);
                    }
                    filter.predict(earlier.intake_kcal);
                    if let Some(kg) = earlier.weight_kg {
                        filter.observe(kg, earlier.intake_kcal.is_some());
                    }
                }
            }
            active = true;
        }
        if i > 0 {
            for _ in days[i - 1].day + 1..day.day {
                filter.predict(None);
            }
            filter.predict(day.intake_kcal);
            if let Some(kg) = day.weight_kg {
                filter.observe(kg, ready && day.intake_kcal.is_some());
            }
        }
        let updated = i > 0 && ready && day.weight_kg.is_some() && day.intake_kcal.is_some();
        result.push(filter.estimate(updated)?);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_formula_and_intervals() {
        assert_eq!(
            formula_estimate(80.0, 180.0, 30.0, FormulaSex::Male, 1.0),
            Some(1780.0)
        );
        assert_eq!(
            formula_estimate(80.0, 180.0, 30.0, FormulaSex::Female, 1.0),
            Some(1614.0)
        );
        assert!(formula_estimate(0.0, 180.0, 30.0, FormulaSex::Male, 1.0).is_none());
        let prior = formula_prior(2000.0).unwrap();
        assert!((prior.interval80().0 - (2000.0 - Z80 * 400.0)).abs() < 1e-9);
        assert!(Prior::new(2000.0, 0.0).is_none());
    }

    #[test]
    fn constant_weight_and_intake_update_expenditure_after_ten_joint_days() {
        let prior = Prior::new(2000.0, 400.0).unwrap();
        let mut days: Vec<_> = (0..11)
            .map(|day| Day {
                day,
                weight_kg: Some(80.0),
                intake_kcal: Some(2400.0),
            })
            .collect();
        let first = infer(&days, prior, 80.0).unwrap();
        assert!(first[..9].iter().all(|p| p.mean == 2000.0 && !p.updated));
        assert!(first[9].updated && first[10].mean > 2000.0);
        assert!(first[10].lower80 < first[10].lower50 && first[10].lower50 < first[10].mean);
        assert!(first[10].upper50 < first[10].upper80);
        days.push(Day {
            day: 11,
            weight_kg: Some(81.0),
            intake_kcal: None,
        });
        let gap = infer(&days, prior, 80.0).unwrap()[11];
        assert!(!gap.updated && gap.mean == first[10].mean && gap.sd > first[10].sd);
        assert_eq!(infer(&days[..11], prior, 80.0).unwrap(), first);
    }

    #[test]
    fn recovers_expenditure_from_synthetic_energy_balance() {
        // 500 kcal/day deficit ≈ 0.455 kg/week, with no water noise.
        let days: Vec<_> = (0..90)
            .map(|day| Day {
                day,
                weight_kg: Some(80.0 - day as f64 * 500.0 / KCAL_PER_KG),
                intake_kcal: Some(2000.0),
            })
            .collect();
        let result = infer(&days, Prior::new(2100.0, 500.0).unwrap(), 80.0).unwrap();
        assert!((result.last().unwrap().mean - 2500.0).abs() < 200.0);
        assert!(result.last().unwrap().sd < result[0].sd);
    }

    #[test]
    fn missing_food_and_sparse_weight_never_observe_expenditure() {
        let prior = Prior::new(2200.0, 300.0).unwrap();
        let days: Vec<_> = (0..30)
            .map(|day| Day {
                day,
                weight_kg: (day % 2 == 0).then_some(80.0 + day as f64 / 10.0),
                intake_kcal: (day % 3 == 0).then_some(1800.0),
            })
            .collect();
        assert!(
            infer(&days, prior, 80.0)
                .unwrap()
                .iter()
                .all(|p| p.mean == 2200.0 && !p.updated)
        );
    }
}
