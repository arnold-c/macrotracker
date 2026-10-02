//! Evidence preparation, program-scoped inference and target projections.
//! Structural home: no model parameters or date policy are changed here.
use crate::Owner;
use crate::request_context::{LocalDate, reporting_today, utc_today};
use axum::{Json, http::StatusCode};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use tracker_db::rusqlite::Connection;

#[derive(Deserialize)]
pub(crate) struct ReportParams {
    pub(crate) date: LocalDate,
    #[serde(default)]
    pub(crate) today: Option<LocalDate>,
}

#[derive(Serialize)]
pub(crate) struct DailyTotal {
    pub(crate) key: String,
    pub(crate) amount: f64,
}

#[derive(Serialize)]
pub(crate) struct DailySummary {
    pub(crate) entry_count: u32,
    pub(crate) logged: bool,
    pub(crate) incomplete: bool,
    pub(crate) nutrients: Vec<DailyTotal>,
}

#[derive(Serialize)]
pub(crate) struct TodaySummary {
    pub(crate) date: String,
    pub(crate) diary: DailySummary,
    pub(crate) target: Option<TargetPayload>,
    pub(crate) trend_kg: Option<f64>,
}

#[derive(Serialize, Clone)]
pub(crate) struct TrendPoint {
    pub(crate) date: String,
    pub(crate) kg: f64,
}

#[derive(Serialize, Clone)]
pub(crate) struct ExpenditurePoint {
    pub(crate) date: String,
    pub(crate) kcal: Option<f64>,
    pub(crate) lower80: Option<f64>,
    pub(crate) upper80: Option<f64>,
    pub(crate) lower50: Option<f64>,
    pub(crate) upper50: Option<f64>,
    pub(crate) trend_kg: Option<f64>,
    pub(crate) updated: bool,
    pub(crate) intake_kcal: Option<f64>,
    pub(crate) reference_kcal: Option<f64>,
}

pub(crate) fn bad_estimate() -> tracker_db::rusqlite::Error {
    tracker_db::rusqlite::Error::InvalidParameterName("expenditure inputs".into())
}

pub(crate) fn formula_prior_for(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
) -> tracker_db::rusqlite::Result<tracker_core::expenditure::Prior> {
    let profile = tracker_db::profile::get(conn, user_id)?.ok_or_else(bad_estimate)?;
    let birth =
        NaiveDate::parse_from_str(&profile.birth_date, "%Y-%m-%d").map_err(|_| bad_estimate())?;
    let age = day
        .years_since(birth)
        .filter(|a| *a > 0)
        .ok_or_else(bad_estimate)?;
    let weight = tracker_db::weigh_ins::list(conn, user_id)?
        .into_iter()
        .rev()
        .find(|w| w.local_date.as_str() <= day.to_string().as_str())
        .ok_or_else(bad_estimate)?;
    let sex = match profile.formula_sex.as_str() {
        "male" => tracker_core::expenditure::FormulaSex::Male,
        "female" => tracker_core::expenditure::FormulaSex::Female,
        _ => return Err(bad_estimate()),
    };
    let mean = tracker_core::expenditure::formula_estimate(
        weight.kg,
        profile.height_cm,
        f64::from(age),
        sex,
        profile.activity_factor,
    )
    .ok_or_else(bad_estimate)?;
    tracker_core::expenditure::formula_prior(mean).ok_or_else(bad_estimate)
}

pub(crate) fn program_prior(
    conn: &Connection,
    user_id: &str,
    goal: &tracker_db::goals::Goal,
    end: NaiveDate,
) -> tracker_db::rusqlite::Result<tracker_core::expenditure::Prior> {
    match (goal.prior_mean, goal.prior_sd) {
        (Some(mean), Some(sd)) => {
            tracker_core::expenditure::Prior::new(mean, sd).ok_or_else(bad_estimate)
        }
        // Pre-migration goals were not seeded: keep their historical
        // behavior, but never use a MacroFactor expenditure as a prior.
        _ => formula_prior_for(conn, user_id, end),
    }
}

pub(crate) fn expenditure_history(
    conn: &Connection,
    user_id: &str,
    end: NaiveDate,
) -> tracker_db::rusqlite::Result<Vec<ExpenditurePoint>> {
    expenditure_history_at(conn, user_id, end, &utc_today().to_string())
}

pub(crate) fn expenditure_history_at(
    conn: &Connection,
    user_id: &str,
    end: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<Vec<ExpenditurePoint>> {
    use std::collections::BTreeMap;
    let reference: BTreeMap<_, _> =
        tracker_db::reference_expenditure::through(conn, user_id, &end.to_string())?
            .into_iter()
            .collect();
    let programs = tracker_db::programs::timeline(conn, user_id, &end.to_string())?;
    let weights = tracker_db::weigh_ins::list(conn, user_id)?;
    let mut measured = BTreeMap::<i32, (f64, usize)>::new();
    for weight in weights {
        if let Ok(day) = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d") {
            if day <= end {
                let entry = measured.entry(day.num_days_from_ce()).or_insert((0.0, 0));
                entry.0 += weight.kg;
                entry.1 += 1;
            }
        }
    }
    let start = programs
        .first()
        .and_then(|p| NaiveDate::parse_from_str(&p.started_on, "%Y-%m-%d").ok());
    let first = measured
        .keys()
        .next()
        .copied()
        .into_iter()
        .chain(start.map(|d| d.num_days_from_ce()))
        .min();
    let mut days = Vec::new();
    if let Some(first) = first {
        for number in first..=end.num_days_from_ce() {
            let day = NaiveDate::from_num_days_from_ce_opt(number).ok_or_else(bad_estimate)?;
            if Some(day) < start {
                continue;
            }
            let summary = tracker_db::summary::for_day_at(conn, user_id, &day.to_string(), today)?;
            let intake = if !summary.logged {
                None
            } else {
                summary
                    .nutrients
                    .iter()
                    .find(|(key, _)| key == "energy")
                    .map(|(_, amount)| *amount)
            };
            days.push(tracker_core::expenditure::Day {
                day: number,
                weight_kg: measured
                    .get(&number)
                    .map(|(sum, count)| sum / *count as f64),
                intake_kcal: intake,
            });
        }
    }
    let mut estimates = BTreeMap::new();
    for program in &programs {
        let from = NaiveDate::parse_from_str(&program.started_on, "%Y-%m-%d")
            .map_err(|_| bad_estimate())?
            .num_days_from_ce();
        let through = program
            .ended_on
            .as_deref()
            .map(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d"))
            .transpose()
            .map_err(|_| bad_estimate())?
            .unwrap_or(end)
            .min(end)
            .num_days_from_ce();
        let segment: Vec<_> = days
            .iter()
            .copied()
            .filter(|day| day.day >= from && day.day <= through)
            .skip_while(|day| measured.range(..=day.day).next_back().is_none())
            .collect();
        let Some(first) = segment.first() else {
            continue;
        };
        let initial_kg = measured
            .range(..=first.day)
            .next_back()
            .map(|(_, (sum, count))| sum / *count as f64);
        let seed_date = NaiveDate::from_num_days_from_ce_opt(first.day).ok_or_else(bad_estimate)?;
        let prior = if let Some(goal) = &program.goal {
            // Freeze legacy formula priors too, so later program/profile edits
            // cannot change the starting distribution of an earlier interval.
            let prior = program_prior(conn, user_id, goal, seed_date).ok();
            if let Some(prior) = prior {
                conn.execute(
                    "UPDATE goals SET prior_mean=?1,prior_sd=?2 WHERE id=?3 AND prior_mean IS NULL",
                    tracker_db::rusqlite::params![prior.mean, prior.sd, goal.id],
                )?;
            }
            prior
        } else {
            match tracker_db::programs::default_prior(conn, user_id)? {
                Some(prior) => Some(prior),
                None => {
                    let prior = formula_prior_for(conn, user_id, seed_date).ok();
                    if let Some(prior) = prior {
                        tracker_db::programs::freeze_default_prior(conn, user_id, prior)?;
                    }
                    prior
                }
            }
        };
        if let Some(points) = prior.and_then(|prior| {
            initial_kg.and_then(|kg| tracker_core::expenditure::infer(&segment, prior, kg))
        }) {
            estimates.extend(
                segment
                    .iter()
                    .zip(points)
                    .map(|(day, point)| (day.day, point)),
            );
        }
    }
    let mut output = BTreeMap::new();
    for day in &days {
        let date = NaiveDate::from_num_days_from_ce_opt(day.day)
            .expect("valid day")
            .to_string();
        let estimate = estimates.get(&day.day);
        output.insert(
            date.clone(),
            ExpenditurePoint {
                date: date.clone(),
                kcal: estimate.map(|p| p.mean),
                lower80: estimate.map(|p| p.lower80),
                upper80: estimate.map(|p| p.upper80),
                lower50: estimate.map(|p| p.lower50),
                upper50: estimate.map(|p| p.upper50),
                trend_kg: estimate.map(|p| p.tissue_kg),
                updated: estimate.is_some_and(|p| p.updated),
                intake_kcal: day.intake_kcal,
                reference_kcal: reference.get(&date).copied(),
            },
        );
    }
    for (date, kcal) in reference {
        output.entry(date.clone()).or_insert(ExpenditurePoint {
            date,
            kcal: None,
            lower80: None,
            upper80: None,
            lower50: None,
            upper50: None,
            trend_kg: None,
            updated: false,
            intake_kcal: None,
            reference_kcal: Some(kcal),
        });
    }
    Ok(output.into_values().collect())
}

#[derive(Serialize)]
pub(crate) struct TargetPayload {
    pub(crate) week_start: String,
    pub(crate) calories: f64,
    pub(crate) protein_g: f64,
    pub(crate) fat_g: f64,
    pub(crate) carbohydrate_g: f64,
    pub(crate) fibre_g: Option<f64>,
    pub(crate) expenditure_kcal: Option<f64>,
    pub(crate) source: &'static str,
}

pub(crate) fn target_for_day(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
    target_for_day_at(conn, user_id, day, &utc_today().to_string())
}

pub(crate) fn target_for_day_at(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
    target_for_day_with_history(conn, user_id, day, today, None)
}

/// Reports reuse one inferred history rather than recalculating it for each day.
pub(crate) fn target_for_day_with_history(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
    today: &str,
    history: Option<&[ExpenditurePoint]>,
) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
    let monday = program_week_start(conn, user_id, day)?;
    let program = tracker_db::programs::for_date(conn, user_id, &day.to_string())?;
    if let Some(goal) = program.as_ref().and_then(|program| program.goal.as_ref()) {
        if let Some(target) =
            tracker_db::goals::for_program_week(conn, user_id, &goal.id, &monday.to_string())?
        {
            return Ok(Some(target.into()));
        }
    }
    if let Some(program) = &program {
        let computed;
        let history = match history {
            Some(history) => history,
            None => {
                computed = expenditure_history_at(conn, user_id, day, today)?;
                &computed
            }
        };
        let date = day.to_string();
        if let Some(point) = history.iter().rev().find(|point| point.date <= date) {
            if let (Some(expenditure), Some(kg)) = (point.kcal, point.trend_kg) {
                let goal = program.goal.as_ref();
                let rate = goal.map_or(0.0, |g| {
                    g.rate_percent_week
                        .map_or(g.rate_kg_week, |percent| kg * percent / 100.0)
                });
                if let Some(target) = tracker_core::targets::weekly_targets(
                    expenditure,
                    rate,
                    kg,
                    tracker_core::targets::MacroStrategy {
                        protein_g_per_kg: goal.map_or(1.5, |g| g.protein_g_kg),
                        fat_g_per_kg: goal.map_or(0.8, |g| g.fat_g_kg),
                        ..Default::default()
                    },
                ) {
                    return Ok(Some(TargetPayload {
                        week_start: monday.to_string(),
                        calories: target.calories,
                        protein_g: target.protein_g,
                        fat_g: target.fat_g,
                        carbohydrate_g: target.carbohydrate_g,
                        fibre_g: Some(target.fibre_g),
                        expenditure_kcal: Some(expenditure),
                        source: "inferred",
                    }));
                }
            }
        }
    }
    Ok(tracker_db::historical_targets::for_date(
        conn,
        user_id,
        &day.to_string(),
        day.weekday().num_days_from_monday() as i32,
    )?
    .map(|target| TargetPayload {
        week_start: monday.to_string(),
        calories: target.calories,
        protein_g: target.protein_g,
        fat_g: target.fat_g,
        carbohydrate_g: target.carbohydrate_g,
        fibre_g: None,
        expenditure_kcal: target.expenditure_kcal,
        source: "import",
    }))
}

pub(crate) fn program_week_start(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
) -> tracker_db::rusqlite::Result<NaiveDate> {
    let offset = if tracker_db::preferences::week_start(conn, user_id)? == "sunday" {
        day.weekday().num_days_from_sunday()
    } else {
        day.weekday().num_days_from_monday()
    };
    Ok(day - Duration::days(i64::from(offset)))
}

#[cfg(test)]
#[test]
fn preferred_program_week_boundary() {
    let conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('week-user')", [])
        .unwrap();
    let day = NaiveDate::from_ymd_opt(2026, 1, 4).unwrap();
    assert_eq!(
        program_week_start(&conn, "week-user", day)
            .unwrap()
            .to_string(),
        "2025-12-29"
    );
    tracker_db::preferences::set_week_start(&conn, "week-user", "sunday").unwrap();
    assert_eq!(program_week_start(&conn, "week-user", day).unwrap(), day);
}

impl From<tracker_db::goals::WeeklyTarget> for TargetPayload {
    fn from(target: tracker_db::goals::WeeklyTarget) -> Self {
        Self {
            week_start: target.week_start,
            calories: target.calories,
            protein_g: target.protein_g,
            fat_g: target.fat_g,
            carbohydrate_g: target.carbohydrate_g,
            fibre_g: Some(target.fibre_g),
            expenditure_kcal: None,
            source: "weekly",
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct BalanceParams {
    pub(crate) from: LocalDate,
    pub(crate) to: LocalDate,
    #[serde(default)]
    pub(crate) today: Option<LocalDate>,
}

#[derive(Serialize)]
pub(crate) struct DayBalance {
    pub(crate) date: String,
    /// Absent when the day is marked incomplete or an entry lacks energy.
    pub(crate) intake_kcal: Option<f64>,
    /// Absent when no target applies to the day.
    pub(crate) target_kcal: Option<f64>,
}

const MAX_BALANCE_DAYS: i64 = 100;

pub(crate) async fn diary_balance(
    state: Owner,
    params: BalanceParams,
) -> Result<Json<Vec<DayBalance>>, StatusCode> {
    let (from, to) = (params.from.day(), params.to.day());
    if to < from || (to - from).num_days() > MAX_BALANCE_DAYS {
        return Err(StatusCode::BAD_REQUEST);
    }
    let today = reporting_today(params.today);
    Ok(Json(
        state
            .db(move |conn, user_id| {
                let dates = tracker_db::diary::dates(
                    conn,
                    user_id,
                    Some((&from.to_string(), &to.to_string())),
                )?;
                dates
                    .into_iter()
                    .map(|date| {
                        let day = NaiveDate::parse_from_str(&date, "%Y-%m-%d").unwrap_or(from);
                        let summary =
                            tracker_db::summary::for_day_at(conn, user_id, &date, &today)?;
                        let intake_kcal = (!summary.incomplete)
                            .then(|| {
                                summary
                                    .nutrients
                                    .iter()
                                    .find(|(key, _)| key == "energy")
                                    .map(|(_, kcal)| *kcal)
                            })
                            .flatten();
                        let target_kcal =
                            target_for_day_at(conn, user_id, day, &today)?.map(|t| t.calories);
                        Ok(DayBalance {
                            date,
                            intake_kcal,
                            target_kcal,
                        })
                    })
                    .collect()
            })
            .await?,
    ))
}

pub(crate) async fn today_summary(
    state: Owner,
    params: ReportParams,
) -> Result<Json<TodaySummary>, StatusCode> {
    let day = params.date.day();
    let today = reporting_today(params.today);
    let (summary, target, weights, inferred_trend) = state
        .db(move |conn, user_id| {
            Ok((
                tracker_db::summary::for_day_at(conn, user_id, &params.date, &today)?,
                target_for_day_at(conn, user_id, day, &today)?,
                tracker_db::weigh_ins::list(conn, user_id)?,
                expenditure_history_at(conn, user_id, day, &today)?
                    .last()
                    .and_then(|p| p.trend_kg),
            ))
        })
        .await?;
    let measurements: Vec<_> = weights
        .into_iter()
        .filter_map(|weight| {
            let measured = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d").ok()?;
            (measured <= day).then_some(tracker_core::trend::WeighIn {
                day: measured.num_days_from_ce(),
                kg: weight.kg,
            })
        })
        .collect();
    let trend_kg = inferred_trend.or_else(|| {
        tracker_core::trend::causal_trend_weights(&measurements, 0.1)
            .and_then(|points| points.last().map(|p| p.kg))
    });
    Ok(Json(TodaySummary {
        date: day.to_string(),
        diary: DailySummary {
            entry_count: summary.entry_count,
            logged: summary.logged,
            incomplete: summary.incomplete,
            nutrients: summary
                .nutrients
                .into_iter()
                .map(|(key, amount)| DailyTotal { key, amount })
                .collect(),
        },
        target,
        trend_kg,
    }))
}

pub(crate) async fn weight_trend(
    state: Owner,
    end: Option<NaiveDate>,
) -> Result<Json<Vec<TrendPoint>>, StatusCode> {
    let (weights, model) = state
        .db(move |conn, user_id| {
            let weights = tracker_db::weigh_ins::list(conn, user_id)?;
            let end = end.or_else(|| {
                weights
                    .last()
                    .and_then(|w| NaiveDate::parse_from_str(&w.local_date, "%Y-%m-%d").ok())
            });
            let model = end
                .map(|day| expenditure_history(conn, user_id, day))
                .transpose()?;
            Ok((weights, model.unwrap_or_default()))
        })
        .await?;
    let measurements: Vec<_> = weights
        .into_iter()
        .map(|weight| {
            let day = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d")
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                .num_days_from_ce();
            Ok(tracker_core::trend::WeighIn { day, kg: weight.kg })
        })
        .collect::<Result<_, StatusCode>>()?;
    let trend = tracker_core::trend::causal_trend_weights(&measurements, 0.1)
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut points: std::collections::BTreeMap<String, f64> = trend
        .into_iter()
        .map(|point| {
            let date = NaiveDate::from_num_days_from_ce_opt(point.day)
                .expect("valid day")
                .to_string();
            (date, point.kg)
        })
        .collect();
    for point in model {
        if let Some(kg) = point.trend_kg {
            points.insert(point.date, kg);
        }
    }
    Ok(Json(
        points
            .into_iter()
            .map(|(date, kg)| TrendPoint { date, kg })
            .collect(),
    ))
}
