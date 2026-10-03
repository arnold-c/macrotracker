//! Equivalence and executed-query gates for request-local report batching.
use super::{
    ExpenditurePoint, bad_estimate, expenditure_history_at, formula_prior_for, model_intake_kcal,
    program_prior,
};
use chrono::{Datelike, NaiveDate};
use std::cell::Cell;
use tracker_db::rusqlite::Connection;
use tracker_db::rusqlite::trace::{TraceEvent, TraceEventCodes};

thread_local! { static QUERIES: Cell<usize> = const { Cell::new(0) }; }
fn trace(event: TraceEvent<'_>) {
    if let TraceEvent::Stmt(_, _) = event {
        QUERIES.with(|count| count.set(count.get() + 1));
    }
}

fn fixture() -> Connection {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('owner'),('foreign');
        INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');",
    )
    .unwrap();
    tracker_db::goals::start_program(
        &mut conn,
        "owner",
        Some(0.0),
        None,
        1.5,
        0.8,
        "2026-01-01",
        tracker_core::expenditure::Prior::new(2500.0, 300.0).unwrap(),
    )
    .unwrap();
    for number in 1..=40 {
        let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + chrono::Duration::days(number - 1);
        let date = day.to_string();
        if number % 5 != 0 {
            conn.execute(
                "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
                VALUES (?1,'owner',?2,?1,'UTC',?3)",
                tracker_db::rusqlite::params![
                    date,
                    format!("{date}T12:00:00Z"),
                    80.0 + number as f64 * 0.01
                ],
            )
            .unwrap();
        }
        for suffix in ["a", "b"] {
            let id = format!("{date}-{suffix}");
            conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
                VALUES (?1,'owner','food',1,100,?2,?3,'UTC')",
                tracker_db::rusqlite::params![id,format!("{date}T12:00:00Z"),date]).unwrap();
            if number != 7 || suffix != "b" {
                conn.execute("INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES (?1,'energy',?2)",
                    tracker_db::rusqlite::params![id,1200.125]).unwrap();
            }
        }
    }
    conn.execute_batch("UPDATE log_entries SET deleted_at='gone' WHERE id='2026-01-04-b';
        INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
        VALUES ('foreign-entry','foreign','food',1,100,'2026-01-02T12:00:00Z','2026-01-02','UTC');
        INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('foreign-entry','energy',99999);").unwrap();
    tracker_db::summary::set_complete(&conn, "owner", "2026-01-03", false).unwrap();
    tracker_db::reference_expenditure::save(&conn, "owner", "2026-01-03", 9999.0).unwrap();
    conn
}

#[test]
fn batched_evidence_matches_daily_queries_and_does_not_scale_with_days() {
    let conn = fixture();
    for end in ["2026-01-10", "2026-02-09"] {
        let end = NaiveDate::parse_from_str(end, "%Y-%m-%d").unwrap();
        let old = legacy_history(&conn, "owner", end, "2026-02-09").unwrap();
        let new = expenditure_history_at(&conn, "owner", end, "2026-02-09").unwrap();
        assert_eq!(
            serde_json::to_value(new).unwrap(),
            serde_json::to_value(old).unwrap()
        );
    }
    conn.trace_v2(TraceEventCodes::SQLITE_TRACE_STMT, Some(trace));
    let count = |end| {
        QUERIES.with(|count| count.set(0));
        expenditure_history_at(
            &conn,
            "owner",
            NaiveDate::parse_from_str(end, "%Y-%m-%d").unwrap(),
            "2026-02-09",
        )
        .unwrap();
        QUERIES.with(Cell::get)
    };
    let short = count("2026-01-10");
    assert_eq!(short, count("2026-02-09"));
    assert!(short <= 8, "bounded evidence queries: {short}");
    assert!(
        expenditure_history_at(
            &conn,
            "foreign",
            NaiveDate::from_ymd_opt(2026, 1, 10).unwrap(),
            "2026-02-09"
        )
        .unwrap()
        .iter()
        .all(|point| point.kcal.is_none())
    );
}

// Temporary characterization reference; removed after the equivalence gate.
fn legacy_history(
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
    let observations: Vec<_> = weights
        .into_iter()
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
        for number in first..=end.num_days_from_ce() {
            let day = NaiveDate::from_num_days_from_ce_opt(number).ok_or_else(bad_estimate)?;
            if Some(day) < start {
                continue;
            }
            let summary = tracker_db::summary::for_day_at(conn, user_id, &day.to_string(), today)?;
            let intake = model_intake_kcal(&summary);
            days.push(tracker_core::expenditure::Day {
                day: number,
                weight_kg: measured.get(&number).copied(),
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
