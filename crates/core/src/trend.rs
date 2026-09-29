//! Daily trend weight from sparse weigh-ins.

/// A weigh-in on a calendar day, represented as an integer day index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeighIn {
    pub day: i32,
    pub kg: f64,
}

/// Interpolate missing days between weigh-ins, then apply an EWMA.
/// `alpha` is the daily weight of the new observation (0 < alpha <= 1).
/// The first observed weight seeds the trend; days outside the observed
/// interval are not extrapolated. Multiple weigh-ins on one day are averaged.
pub fn trend_weights(weigh_ins: &[WeighIn], alpha: f64) -> Option<Vec<WeighIn>> {
    if !(alpha > 0.0 && alpha <= 1.0)
        || !alpha.is_finite()
        || weigh_ins.iter().any(|w| !w.kg.is_finite() || w.kg <= 0.0)
    {
        return None;
    }
    if weigh_ins.is_empty() {
        return Some(Vec::new());
    }
    let mut sorted = weigh_ins.to_vec();
    sorted.sort_by_key(|w| w.day);
    let mut daily: Vec<WeighIn> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    for weigh_in in sorted {
        if let Some(last) = daily.last_mut() {
            if last.day == weigh_in.day {
                let count = counts.last_mut().unwrap();
                last.kg += (weigh_in.kg - last.kg) / (*count + 1) as f64;
                *count += 1;
                continue;
            }
        }
        daily.push(weigh_in);
        counts.push(1);
    }

    let mut result = vec![daily[0]];
    let mut trend = daily[0].kg;
    for pair in daily.windows(2) {
        let [previous, next] = [pair[0], pair[1]];
        let gap = i64::from(next.day) - i64::from(previous.day);
        for offset in 1..=gap {
            let observed = previous.kg + (next.kg - previous.kg) * offset as f64 / gap as f64;
            trend += alpha * (observed - trend);
            result.push(WeighIn {
                day: (i64::from(previous.day) + offset) as i32,
                kg: trend,
            });
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_before_smoothing() {
        let result = trend_weights(
            &[WeighIn { day: 2, kg: 82.0 }, WeighIn { day: 0, kg: 80.0 }],
            0.5,
        )
        .unwrap();
        assert_eq!(
            result,
            vec![
                WeighIn { day: 0, kg: 80.0 },
                WeighIn { day: 1, kg: 80.5 },
                WeighIn { day: 2, kg: 81.25 }
            ]
        );
    }

    #[test]
    fn averages_multiple_measurements_on_one_day() {
        assert_eq!(
            trend_weights(
                &[WeighIn { day: 0, kg: 80.0 }, WeighIn { day: 0, kg: 82.0 }],
                0.2
            )
            .unwrap(),
            vec![WeighIn { day: 0, kg: 81.0 }]
        );
    }

    #[test]
    fn rejects_invalid_inputs() {
        assert!(trend_weights(&[], 0.0).is_none());
        assert!(
            trend_weights(
                &[WeighIn {
                    day: 0,
                    kg: f64::NAN
                }],
                0.2
            )
            .is_none()
        );
        assert_eq!(trend_weights(&[], 0.2), Some(vec![]));
    }
}
