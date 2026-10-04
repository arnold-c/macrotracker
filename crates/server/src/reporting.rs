//! Evidence preparation, program-scoped inference and target projections.
//! Structural home: no model parameters or date policy are changed here.
mod intake;
#[cfg(test)]
mod tests;
mod trend;
pub(crate) use intake::display_intake;
use intake::model_intake_kcal;
pub(crate) use trend::{FallbackDate, fill_causal_trend};

use crate::Owner;
use crate::request_context::{LocalDate, reporting_today};
use axum::{Json, extract::Query, http::StatusCode};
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

pub(crate) struct PreparedHistory {
    pub(crate) points: Vec<ExpenditurePoint>,
    pub(crate) weights: Vec<tracker_db::weigh_ins::WeighIn>,
    pub(crate) programs: Vec<tracker_db::programs::Program>,
}

pub(crate) fn expenditure_history_at(
    conn: &Connection,
    user_id: &str,
    end: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<Vec<ExpenditurePoint>> {
    Ok(prepare_history_at(conn, user_id, end, today)?.points)
}

pub(crate) fn prepare_history_at(
    conn: &Connection,
    user_id: &str,
    end: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<PreparedHistory> {
    let programs = tracker_db::programs::timeline(conn, user_id, &end.to_string())?;
    let weights = tracker_db::weigh_ins::list(conn, user_id)?;
    let points = history_from(conn, user_id, end, today, &programs, &weights)?;
    Ok(PreparedHistory {
        points,
        weights,
        programs,
    })
}

fn history_from(
    conn: &Connection,
    user_id: &str,
    end: NaiveDate,
    today: &str,
    programs: &[tracker_db::programs::Program],
    weights: &[tracker_db::weigh_ins::WeighIn],
) -> tracker_db::rusqlite::Result<Vec<ExpenditurePoint>> {
    use std::collections::BTreeMap;
    let reference: BTreeMap<_, _> =
        tracker_db::reference_expenditure::through(conn, user_id, &end.to_string())?
            .into_iter()
            .collect();
    let observations: Vec<_> = weights
        .iter()
        .filter_map(|weight| {
            let day = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d").ok()?;
            (day <= end).then_some(tracker_core::trend::WeighIn {
                day: day.num_days_from_ce(),
                kg: weight.kg,
            })
        })
        .collect();
    let measured: BTreeMap<_, _> = tracker_core::trend::daily_mean_weights(
        &observations,
        tracker_core::trend::MeanRounding::SumThenDivide,
    )
    .into_iter()
    .map(|weight| (weight.day, weight.kg))
    .collect();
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
        let from = NaiveDate::from_num_days_from_ce_opt(first).ok_or_else(bad_estimate)?;
        let summaries = tracker_db::summary::for_range_at(
            conn,
            user_id,
            &from.to_string(),
            &end.to_string(),
            today,
        )?;
        for number in first..=end.num_days_from_ce() {
            let day = NaiveDate::from_num_days_from_ce_opt(number).ok_or_else(bad_estimate)?;
            if Some(day) < start {
                continue;
            }
            let intake = summaries.get(&day.to_string()).and_then(model_intake_kcal);
            days.push(tracker_core::expenditure::Day {
                day: number,
                weight_kg: measured.get(&number).copied(),
                intake_kcal: intake,
            });
        }
    }
    let mut estimates = BTreeMap::new();
    for program in programs {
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
        let initial_kg = measured.range(..=first.day).next_back().map(|(_, kg)| *kg);
        let seed_date = NaiveDate::from_num_days_from_ce_opt(first.day).ok_or_else(bad_estimate)?;
        let prior = if let Some(goal) = &program.goal {
            // Freeze legacy formula priors too, so later program/profile edits
            // cannot change the starting distribution of an earlier interval.
            let prior = program_prior(conn, user_id, goal, seed_date).ok();
            if let Some(prior) = prior {
                tracker_db::programs::freeze_program_prior(conn, user_id, &goal.id, prior)?;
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
    let programs = tracker_db::programs::timeline(conn, user_id, &day.to_string())?;
    TargetContext::new(conn, user_id, &programs)?.target(conn, user_id, day, today, history)
}

pub(crate) struct TargetContext<'a> {
    programs: &'a [tracker_db::programs::Program],
    week_start: String,
}

impl<'a> TargetContext<'a> {
    pub(crate) fn new(
        conn: &Connection,
        user: &str,
        programs: &'a [tracker_db::programs::Program],
    ) -> tracker_db::rusqlite::Result<Self> {
        Ok(Self {
            programs,
            week_start: tracker_db::preferences::week_start(conn, user)?,
        })
    }
    pub(crate) fn target(
        &self,
        conn: &Connection,
        user_id: &str,
        day: NaiveDate,
        today: &str,
        history: Option<&[ExpenditurePoint]>,
    ) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
        let monday = week_start_on(day, &self.week_start);
        let date = day.to_string();
        let program = self.programs.iter().rev().find(|program| {
            program.started_on.as_str() <= date.as_str()
                && program
                    .ended_on
                    .as_deref()
                    .is_none_or(|end| date.as_str() <= end)
        });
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
}

pub(crate) fn program_week_start(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
) -> tracker_db::rusqlite::Result<NaiveDate> {
    Ok(week_start_on(
        day,
        &tracker_db::preferences::week_start(conn, user_id)?,
    ))
}

fn week_start_on(day: NaiveDate, preference: &str) -> NaiveDate {
    let offset = if preference == "sunday" {
        day.weekday().num_days_from_sunday()
    } else {
        day.weekday().num_days_from_monday()
    };
    day - Duration::days(i64::from(offset))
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

fn balance_for_range(
    conn: &Connection,
    user: &str,
    from: NaiveDate,
    to: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<Vec<DayBalance>> {
    let dates = tracker_db::diary::dates(conn, user, Some((&from.to_string(), &to.to_string())))?;
    // Preserve empty-range behavior: no inference or prior freezing without rows.
    if dates.is_empty() {
        return Ok(Vec::new());
    }
    let prepared = prepare_history_at(conn, user, to, today)?;
    let targets = TargetContext::new(conn, user, &prepared.programs)?;
    let summaries =
        tracker_db::summary::for_range_at(conn, user, &from.to_string(), &to.to_string(), today)?;
    dates
        .into_iter()
        .map(|date| {
            let day = NaiveDate::parse_from_str(&date, "%Y-%m-%d").unwrap_or(from);
            let empty = tracker_db::summary::DailySummary::default();
            let summary = summaries.get(&date).unwrap_or(&empty);
            let target_kcal = targets
                .target(conn, user, day, today, Some(&prepared.points))?
                .map(|target| target.calories);
            Ok(DayBalance {
                date,
                intake_kcal: display_intake(&summary, "energy"),
                target_kcal,
            })
        })
        .collect()
}

pub(crate) async fn diary_balance(
    state: Owner,
    params: BalanceParams,
) -> Result<Json<Vec<DayBalance>>, StatusCode> {
    let (from, to) = (params.from.day(), params.to.day());
    if to < from || (to - from).num_days() > MAX_BALANCE_DAYS {
        return Err(StatusCode::BAD_REQUEST);
    }
    let today = reporting_today(params.today);
    state
        .db(move |conn, user| balance_for_range(conn, user, from, to, &today))
        .await
        .map(Json)
}

fn daily_report(
    conn: &Connection,
    user: &str,
    date: &LocalDate,
    today: &str,
) -> tracker_db::rusqlite::Result<TodaySummary> {
    let day = date.day();
    let prepared = prepare_history_at(conn, user, day, today)?;
    let target = TargetContext::new(conn, user, &prepared.programs)?.target(
        conn,
        user,
        day,
        today,
        Some(&prepared.points),
    )?;
    let mut history = prepared.points;
    let summary = tracker_db::summary::for_day_at(conn, user, date, today)?;
    let measurements: Vec<_> = prepared
        .weights
        .into_iter()
        .filter_map(|weight| {
            let measured = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d").ok()?;
            (measured <= day).then_some(tracker_core::trend::WeighIn {
                day: measured.num_days_from_ce(),
                kg: weight.kg,
            })
        })
        .collect();
    let trend_kg = history.last().and_then(|point| point.trend_kg).or_else(|| {
        let fallback = fill_causal_trend(&mut history, &measurements, FallbackDate::LatestObserved);
        history
            .last()
            .and_then(|point| point.trend_kg)
            .or_else(|| fallback.as_ref().and_then(|fallback| fallback.last_kg))
    });
    Ok(TodaySummary {
        date: day.to_string(),
        target,
        trend_kg,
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
    })
}

pub(crate) async fn today_summary(
    state: Owner,
    params: ReportParams,
) -> Result<Json<TodaySummary>, StatusCode> {
    let today = reporting_today(params.today);
    state
        .db(move |conn, user| daily_report(conn, user, &params.date, &today))
        .await
        .map(Json)
}

pub(crate) async fn weight_trend(
    state: Owner,
    end: Option<NaiveDate>,
    today: String,
) -> Result<Json<Vec<TrendPoint>>, StatusCode> {
    let (weights, mut model) = state
        .db(move |conn, user_id| {
            let weights = tracker_db::weigh_ins::list(conn, user_id)?;
            let end = end.or_else(|| {
                weights
                    .last()
                    .and_then(|w| NaiveDate::parse_from_str(&w.local_date, "%Y-%m-%d").ok())
            });
            let model = end
                .map(|day| expenditure_history_at(conn, user_id, day, &today))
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
    let mut points = fill_causal_trend(&mut model, &measurements, FallbackDate::ExactDay)
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?
        .points;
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

async fn expenditure_series(
    state: Owner,
    axum::extract::Query(params): axum::extract::Query<ReportParams>,
) -> Result<Json<Vec<ExpenditurePoint>>, StatusCode> {
    let day = params.date.day();
    let today = reporting_today(params.today);
    Ok(Json(
        state
            .db(move |conn, user_id| expenditure_history_at(conn, user_id, day, &today))
            .await?,
    ))
}

#[derive(Deserialize)]
struct OptionalDate {
    date: Option<LocalDate>,
    today: Option<LocalDate>,
}

async fn trend_endpoint(
    state: Owner,
    Query(params): Query<OptionalDate>,
) -> Result<Json<Vec<TrendPoint>>, StatusCode> {
    weight_trend(
        state,
        params.date.map(|date| date.day()),
        reporting_today(params.today),
    )
    .await
}

pub(crate) fn route() -> axum::Router<crate::AppState> {
    axum::Router::new()
        .route("/api/v1/weight-trend", axum::routing::get(trend_endpoint))
        .route(
            "/api/v1/expenditure",
            axum::routing::get(expenditure_series),
        )
}
