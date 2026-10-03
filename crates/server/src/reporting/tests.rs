//! Equivalence and executed-query gates for request-local report batching.
use super::expenditure_history_at;
use chrono::{Duration, NaiveDate};
use std::cell::Cell;
use tracker_core::food::FoodSource;
use tracker_db::foods;
use tracker_db::rusqlite::Connection;
use tracker_db::rusqlite::trace::{TraceEvent, TraceEventCodes};

thread_local! { static QUERIES: Cell<usize> = const { Cell::new(0) };
static EVIDENCE_LOADS: Cell<usize> = const { Cell::new(0) };
static TIMELINES: Cell<usize> = const { Cell::new(0) };
static PREFERENCES: Cell<usize> = const { Cell::new(0) }; }
fn trace(event: TraceEvent<'_>) {
    if let TraceEvent::Stmt(_, sql) = event {
        if sql.contains("FROM goals WHERE user_id") && sql.contains("started_on<=?2") {
            TIMELINES.with(|count| count.set(count.get() + 1));
        }
        if sql.contains("SELECT week_start FROM preferences") {
            PREFERENCES.with(|count| count.set(count.get() + 1));
        }
        if sql.contains("FROM reference_expenditure") {
            EVIDENCE_LOADS.with(|count| count.set(count.get() + 1));
        }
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
        &tracker_db::goals::ProgramInput {
            start: tracker_db::goals::ProgramStart::Confirmed {
                started_on: "2026-01-01",
                prior: tracker_core::expenditure::Prior::new(2500.0, 300.0).unwrap(),
                target_weight_kg: None,
            },
            ..tracker_db::goals::ProgramInput::configuration("owner", Some(0.0), None, 1.5, 0.8)
        },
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
        let new = expenditure_history_at(&conn, "owner", end, "2026-02-09").unwrap();
        for point in &new {
            let daily =
                tracker_db::summary::for_day_at(&conn, "owner", &point.date, "2026-02-09").unwrap();
            let expected = daily
                .logged
                .then(|| {
                    daily
                        .nutrients
                        .iter()
                        .find(|(key, _)| key == "energy")
                        .map(|(_, amount)| *amount)
                })
                .flatten();
            assert_eq!(point.intake_kcal, expected, "{}", point.date);
        }
        assert_eq!(new[0].kcal, Some(2500.0));
        assert_eq!(new[2].intake_kcal, None);
        assert_eq!(new[2].reference_kcal, Some(9999.0));
        assert_eq!(new[3].intake_kcal, Some(1200.125));
        assert_eq!(new[6].intake_kcal, None);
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

#[test]
fn one_history_targets_match_independent_day_inference() {
    let mut conn = fixture();
    tracker_db::goals::start_program(
        &mut conn,
        &tracker_db::goals::ProgramInput {
            start: tracker_db::goals::ProgramStart::Confirmed {
                started_on: "2026-01-16",
                prior: tracker_core::expenditure::Prior::new(3000.0, 600.0).unwrap(),
                target_weight_kg: None,
            },
            ..tracker_db::goals::ProgramInput::configuration("owner", Some(-0.5), None, 1.5, 0.8)
        },
    )
    .unwrap();
    tracker_db::goals::check_in(
        &conn,
        &tracker_db::goals::CheckInInput::boundary("owner", "2026-01-19", 3000.0, 80.0),
    )
    .unwrap();
    let end = NaiveDate::from_ymd_opt(2026, 2, 9).unwrap();
    let history = expenditure_history_at(&conn, "owner", end, "2026-02-09").unwrap();
    let programs = tracker_db::programs::timeline(&conn, "owner", &end.to_string()).unwrap();
    let targets = super::TargetContext::new(&conn, "owner", &programs).unwrap();
    for offset in 0..40 {
        let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + chrono::Duration::days(offset);
        let independent = super::target_for_day_at(&conn, "owner", day, "2026-02-09").unwrap();
        let shared = targets
            .target(&conn, "owner", day, "2026-02-09", Some(&history))
            .unwrap();
        assert_eq!(
            serde_json::to_value(shared).unwrap(),
            serde_json::to_value(independent).unwrap(),
            "{day}"
        );
    }
}

#[test]
fn balance_and_daily_report_infer_once_per_request() {
    let conn = fixture();
    conn.trace_v2(TraceEventCodes::SQLITE_TRACE_STMT, Some(trace));
    for to in ["2026-01-10", "2026-02-09"] {
        EVIDENCE_LOADS.with(|count| count.set(0));
        TIMELINES.with(|count| count.set(0));
        PREFERENCES.with(|count| count.set(0));
        let from = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let to = NaiveDate::parse_from_str(to, "%Y-%m-%d").unwrap();
        let actual = super::balance_for_range(&conn, "owner", from, to, "2026-02-09").unwrap();
        assert_eq!(EVIDENCE_LOADS.with(Cell::get), 1);
        assert_eq!(TIMELINES.with(Cell::get), 1);
        assert_eq!(PREFERENCES.with(Cell::get), 1);
        for point in actual {
            let day = NaiveDate::parse_from_str(&point.date, "%Y-%m-%d").unwrap();
            let target = super::target_for_day_at(&conn, "owner", day, "2026-02-09").unwrap();
            assert_eq!(point.target_kcal, target.map(|target| target.calories));
        }
        let date = super::LocalDate::try_from(to.to_string()).unwrap();
        EVIDENCE_LOADS.with(|count| count.set(0));
        let actual = super::daily_report(&conn, "owner", &date, "2026-02-09").unwrap();
        assert_eq!(EVIDENCE_LOADS.with(Cell::get), 1);
        let old_target = super::target_for_day_at(&conn, "owner", to, "2026-02-09").unwrap();
        assert_eq!(
            serde_json::to_value(actual.target).unwrap(),
            serde_json::to_value(old_target).unwrap()
        );
        let old_history = expenditure_history_at(&conn, "owner", to, "2026-02-09").unwrap();
        assert_eq!(
            actual.trend_kg,
            old_history.last().and_then(|point| point.trend_kg)
        );
    }
    EVIDENCE_LOADS.with(|count| count.set(0));
    assert!(
        super::balance_for_range(
            &conn,
            "missing",
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 2, 9).unwrap(),
            "2026-02-09"
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(EVIDENCE_LOADS.with(Cell::get), 0);
}

#[tokio::test]
async fn expenditure_requires_ten_paired_days_and_keeps_reference_separate() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('test')", [])
        .unwrap();
    tracker_db::goals::start_program(
        &mut conn,
        &tracker_db::goals::ProgramInput {
            start: tracker_db::goals::ProgramStart::Confirmed {
                started_on: "2026-01-01",
                prior: tracker_core::expenditure::Prior::new(2000.0, 400.0).unwrap(),
                target_weight_kg: None,
            },
            ..tracker_db::goals::ProgramInput::configuration("test", Some(0.0), None, 1.5, 0.8)
        },
    )
    .unwrap();
    tracker_db::reference_expenditure::save(&conn, "test", "2026-01-15", 9999.0).unwrap();
    let food_id = foods::insert_food(
        &conn,
        &foods::NewFood {
            source: FoodSource::Custom,
            source_id: None,
            name: "Meal".into(),
            brand: None,
            aliases: None,
            nutrients: vec![("energy", 2400.0)],
            portions: vec![],
            barcodes: vec![],
        },
    )
    .unwrap()
    .unwrap();
    for offset in 0..15 {
        let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + Duration::days(offset);
        let text = day.to_string();
        let instant = format!("{text}T12:00:00Z");
        tracker_db::weigh_ins::add(
            &conn,
            &tracker_db::weigh_ins::NewWeighIn {
                user_id: "test",
                measured_at: &instant,
                local_date: &text,
                time_zone: "UTC",
                kg: 80.0,
            },
        )
        .unwrap();
        if offset < 14 {
            tracker_db::diary::add_entry(
                &mut conn,
                &tracker_db::diary::NewEntry {
                    user_id: "test",
                    food_id: &food_id,
                    portion_id: foods::GRAMS_100_ID,
                    quantity: 1.0,
                    eaten_at: &instant,
                    local_date: &text,
                    time_zone: "UTC",
                },
            )
            .unwrap();
        }
    }
    let end = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
    let points = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
    assert!(
        points[..9]
            .iter()
            .all(|point| point.kcal == Some(2000.0) && !point.updated)
    );
    assert!(points[9].updated);
    assert!(points[13].kcal.unwrap() > 2000.0 && points[13].kcal.unwrap() < 2400.0);
    assert_eq!(points[14].intake_kcal, None);
    assert!(!points[14].updated);
    assert_eq!(points[14].kcal, points[13].kcal);
    assert!(points[14].upper80.unwrap() > points[13].upper80.unwrap());
    assert_eq!(points[14].reference_kcal, Some(9999.0));

    // An explicit complete marker cannot turn an empty day into zero
    // intake; an incomplete marker excludes even a non-empty day.
    tracker_db::summary::set_complete(&conn, "test", "2026-01-15", true).unwrap();
    let marked = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
    assert_eq!(marked[14].intake_kcal, None);
    assert_eq!(marked[13].intake_kcal, Some(2400.0));
    tracker_db::summary::set_complete(&conn, "test", "2026-01-14", false).unwrap();
    let incomplete = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
    assert_eq!(incomplete[13].intake_kcal, None);
    assert_eq!(incomplete[14].intake_kcal, None);
}
