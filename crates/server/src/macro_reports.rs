//! Daily macro intake versus the target applicable on that historical day.
use crate::Owner;
use crate::reporting::{
    ReportParams, bad_estimate, expenditure_history_at, target_for_day_with_history,
};
use crate::request_context::reporting_today;
use axum::{Json, extract::Query, http::StatusCode};
use chrono::{Duration, NaiveDate};
use serde::Serialize;
use tracker_db::rusqlite::Connection;

#[derive(Serialize, Default)]
struct Macros {
    protein_g: Option<f64>,
    carbohydrate_g: Option<f64>,
    fat_g: Option<f64>,
}

#[derive(Serialize)]
pub(super) struct MacroDay {
    date: String,
    intake: Macros,
    target: Macros,
}

fn history(
    conn: &Connection,
    user: &str,
    end: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<Vec<MacroDay>> {
    let first: Option<String> = conn.query_row(
        "SELECT min(local_date) FROM log_entries WHERE user_id=?1 AND deleted_at IS NULL AND local_date<=?2",
        tracker_db::rusqlite::params![user, end.to_string()], |row| row.get(0))?;
    let Some(first) = first else {
        return Ok(Vec::new());
    };
    let first = NaiveDate::parse_from_str(&first, "%Y-%m-%d").map_err(|_| bad_estimate())?;
    if (end - first).num_days() > 36_600 {
        return Err(bad_estimate());
    }
    let estimates = expenditure_history_at(conn, user, end, today)?;
    let mut points = Vec::new();
    for offset in 0..=(end - first).num_days() {
        let day = first + Duration::days(offset);
        let date = day.to_string();
        let summary = tracker_db::summary::for_day_at(conn, user, &date, today)?;
        let amount = |key: &str| {
            if summary.incomplete || summary.entry_count == 0 {
                return None;
            }
            summary
                .nutrients
                .iter()
                .find(|(nutrient, _)| nutrient == key)
                .map(|(_, amount)| *amount)
        };
        let intake = Macros {
            protein_g: amount("protein"),
            carbohydrate_g: amount("carbohydrate"),
            fat_g: amount("fat"),
        };
        let target = target_for_day_with_history(conn, user, day, today, Some(&estimates))?
            .map(|target| Macros {
                protein_g: Some(target.protein_g),
                carbohydrate_g: Some(target.carbohydrate_g),
                fat_g: Some(target.fat_g),
            })
            .unwrap_or_default();
        points.push(MacroDay {
            date,
            intake,
            target,
        });
    }
    Ok(points)
}

pub(super) async fn series(
    state: Owner,
    Query(params): Query<ReportParams>,
) -> Result<Json<Vec<MacroDay>>, StatusCode> {
    let end = params.date.day();
    let today = reporting_today(params.today);
    state
        .db(move |conn, user| history(conn, user, end, &today))
        .await
        .map(Json)
}

#[cfg(test)]
mod tests {
    use super::history;
    use chrono::NaiveDate;
    use tracker_db::foods;

    #[test]
    fn macro_history_preserves_unknowns_incomplete_days_and_owner_scope() {
        let conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('alice'),('bob')", [])
            .unwrap();
        let id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: tracker_core::food::FoodSource::Cnf,
                source_id: Some("macro".into()),
                name: "Macro food".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0), ("protein", 10.0), ("fat", 0.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','alice',?1,1,100,'2026-01-05T12:00:00Z','2026-01-05','UTC')", [&id]).unwrap();
        conn.execute("INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','protein',10),('entry','fat',0)", []).unwrap();
        tracker_db::historical_targets::save(
            &conn,
            "alice",
            &tracker_db::historical_targets::HistoricalTarget {
                program_date: "2026-01-05".into(),
                weekday: 0,
                calories: 2000.0,
                protein_g: 100.0,
                fat_g: 60.0,
                carbohydrate_g: 265.0,
                expenditure_kcal: None,
            },
        )
        .unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 1, 6).unwrap();
        let report = history(&conn, "alice", end, "2026-01-06").unwrap();
        assert_eq!(report.len(), 2);
        assert_eq!(report[0].intake.protein_g, Some(10.0));
        assert_eq!(report[0].intake.fat_g, Some(0.0));
        assert_eq!(report[0].intake.carbohydrate_g, None);
        assert_eq!(report[0].target.protein_g, Some(100.0));
        assert_eq!(report[1].intake.protein_g, None);
        assert_eq!(report[1].target.protein_g, None);
        assert!(history(&conn, "bob", end, "2026-01-06").unwrap().is_empty());
        tracker_db::summary::set_complete(&conn, "alice", "2026-01-05", false).unwrap();
        assert_eq!(
            history(&conn, "alice", end, "2026-01-06").unwrap()[0]
                .intake
                .protein_g,
            None
        );
    }
}
