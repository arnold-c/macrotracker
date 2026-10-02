//! Check-in validation errors are actionable domain messages, not bare HTTP 400s.
use super::*;

#[derive(Debug, Serialize)]
pub(super) struct Problem {
    code: &'static str,
    message: String,
}

impl Problem {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

type Calculation = tracker_db::rusqlite::Result<Result<tracker_db::goals::WeeklyTarget, Problem>>;

fn calculate(conn: &Connection, user: &str, week: NaiveDate) -> Calculation {
    let date = week.to_string();
    if program_week_start(conn, user, week)? != week {
        return Ok(Err(Problem::new("invalid_week_start", "Choose the first day of the week configured in Settings → User.")));
    }
    let goal = tracker_db::programs::for_date(conn, user, &date)?.and_then(|program| program.goal);
    let Some(goal) = goal else {
        return Ok(Err(Problem::new("no_program", format!("No active program covers {date}, the start of this check-in week. A program started later in the week can first check in at the next week boundary; its inferred diary targets remain available meanwhile."))));
    };
    if goal.started_on.as_deref().is_some_and(|start| start >= date.as_str()) {
        return Ok(Err(Problem::new("program_has_no_prior_history", format!("This program starts on {date}. Its first weekly check-in is next week: check-ins use this program's expenditure through the preceding day. Its starting targets remain available in the diary."))));
    }
    let weights = tracker_db::weigh_ins::list(conn, user)?;
    let latest = weights.iter().filter_map(|weight| {
        let day = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d").ok()?;
        (day < week).then_some((day, weight.kg))
    }).max_by_key(|(day, _)| *day);
    let Some((last_day, last_kg)) = latest else {
        return Ok(Err(Problem::new("missing_prior_weigh_in", format!("This check-in needs a weigh-in dated before {date}. A weigh-in on or after the week starts cannot be used for this historical calculation. Current inferred diary targets remain available; check in next week after recording weigh-ins."))));
    };
    if (week - last_day).num_days() > 28 {
        return Ok(Err(Problem::new("stale_prior_weigh_in", format!("The latest weigh-in before {date} is {last_day}, more than 28 days earlier. Weekly check-in needs a weigh-in within the preceding 28 days."))));
    }
    let preceding = week - Duration::days(1);
    let history = expenditure_history(conn, user, preceding)?;
    let Some((estimate, trend_kg)) = history.last().and_then(|point| point.kcal.map(|estimate| (estimate, point.trend_kg))) else {
        return Ok(Err(Problem::new("expenditure_unavailable", format!("Expenditure could not be estimated through {preceding}. Save your user profile or confirm the program's starting expenditure prior, and ensure the program has a weigh-in before this check-in week."))));
    };
    let target = tracker_db::goals::check_in(conn, user, &date, estimate, trend_kg.unwrap_or(last_kg));
    match target {
        Ok(target) => Ok(Ok(target)),
        Err(tracker_db::rusqlite::Error::InvalidParameterName(reason)) if reason == "unachievable target" => {
            Ok(Err(Problem::new("unachievable_target", "The program's weight-change rate and macro goals cannot produce valid calorie targets at this expenditure. Review the weekly rate and protein/fat goals.")))
        }
        Err(error) => Err(error),
    }
}

pub(super) async fn check_in(State(state): State<AppState>, Path(date): Path<String>)
    -> Result<Json<TargetPayload>, (StatusCode, Json<Problem>)> {
    let week = NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| (
        StatusCode::BAD_REQUEST, Json(Problem::new("invalid_date", "Choose a valid check-in date."))))?;
    let user = state.user_id.clone();
    let result = with_db(state, move |conn| calculate(conn, &user, week)).await.map_err(|status| (
        status, Json(Problem::new("check_in_failed", "Could not calculate weekly targets due to a database error. Try again or check the server logs."))))?;
    result.map(|target| Json(target.into())).map_err(|problem| (StatusCode::BAD_REQUEST, Json(problem)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_db::rusqlite::params;

    fn fixture() -> Connection {
        let conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", []).unwrap();
        conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd)
            VALUES ('goal','user',0,1.5,0.8,'2026-01-01',2500,300)", []).unwrap();
        conn
    }
    fn weight(conn: &Connection, day: &str) {
        tracker_db::weigh_ins::add(conn, &tracker_db::weigh_ins::NewWeighIn {
            user_id: "user", measured_at: &format!("{day}T12:00:00Z"), local_date: day, time_zone: "UTC", kg: 80.0,
        }).unwrap();
    }
    fn problem(conn: &Connection, day: &str) -> Problem {
        calculate(conn, "user", NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap()).unwrap().unwrap_err()
    }

    #[test]
    fn explains_missing_and_stale_prior_weigh_ins_without_using_future_weights() {
        let conn = fixture();
        weight(&conn, "2026-01-05");
        let missing = problem(&conn, "2026-01-05");
        assert_eq!(missing.code, "missing_prior_weigh_in");
        assert!(missing.message.contains("before 2026-01-05"));
        weight(&conn, "2025-12-01");
        assert_eq!(problem(&conn, "2026-01-05").code, "stale_prior_weigh_in");
    }
    #[test]
    fn explains_new_program_and_missing_expenditure() {
        let conn = fixture();
        conn.execute("UPDATE goals SET started_on='2026-01-05'", []).unwrap();
        assert_eq!(problem(&conn, "2026-01-05").code, "program_has_no_prior_history");
        conn.execute("UPDATE goals SET started_on='2026-01-06'", []).unwrap();
        assert_eq!(problem(&conn, "2026-01-05").code, "no_program");
        conn.execute("UPDATE goals SET started_on='2026-01-01',prior_mean=NULL,prior_sd=NULL", []).unwrap();
        weight(&conn, "2026-01-04");
        assert_eq!(problem(&conn, "2026-01-05").code, "expenditure_unavailable");
    }
    #[tokio::test]
    async fn endpoint_returns_actionable_json_for_both_frontend_flows() {
        use axum::{body::{Body, to_bytes}, http::Request};
        use tower::ServiceExt;
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", []).unwrap();
        conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd)
            VALUES ('goal','user',0,1.5,0.8,'2026-01-01',2500,300)", []).unwrap();
        drop(conn);
        let response = app(AppState { database: Arc::new(database), user_id: "user".into() })
            .oneshot(Request::builder().method("POST").uri("/api/v1/check-ins/2026-01-05").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let problem: serde_json::Value = serde_json::from_slice(&to_bytes(response.into_body(), 10_000).await.unwrap()).unwrap();
        assert_eq!(problem["code"], "missing_prior_weigh_in");
        assert!(problem["message"].as_str().unwrap().contains("before 2026-01-05"));
    }

    #[test]
    fn respects_sunday_boundaries_and_preserves_successful_calculation() {
        let conn = fixture();
        tracker_db::preferences::set_week_start(&conn, "user", "sunday").unwrap();
        weight(&conn, "2026-01-03");
        let target = calculate(&conn, "user", NaiveDate::from_ymd_opt(2026,1,4).unwrap()).unwrap().unwrap();
        assert_eq!(target.week_start, "2026-01-04");
        assert_eq!(target.calories, 2500.0);
        assert_eq!(problem(&conn, "2026-01-05").code, "invalid_week_start");
        conn.execute("UPDATE goals SET rate_kg_week=-10 WHERE id=?1", params!["goal"]).unwrap();
        assert_eq!(problem(&conn, "2026-01-04").code, "unachievable_target");
    }
}
