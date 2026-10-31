//! Versioned goals and stored weekly check-in targets.

use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use tracker_core::targets::{MacroStrategy, Targets};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Goal {
    pub id: String,
    pub rate_kg_week: f64,
    pub rate_percent_week: Option<f64>,
    pub protein_g_kg: f64,
    pub fat_g_kg: f64,
    pub started_on: Option<String>,
    pub prior_mean: Option<f64>,
    pub prior_sd: Option<f64>,
    pub target_weight_kg: Option<f64>,
}

pub fn current(conn: &Connection, user_id: &str) -> Result<Option<Goal>> {
    conn.query_row("SELECT id, rate_kg_week, protein_g_kg, fat_g_kg, rate_percent_week, started_on, prior_mean, prior_sd, target_weight_kg FROM goals
        WHERE user_id = ?1 AND deleted_at IS NULL AND superseded=0 AND ended_on IS NULL ORDER BY started_on DESC, id DESC LIMIT 1",
        [user_id], |row| Ok(Goal { id: row.get(0)?, rate_kg_week: row.get(1)?,
            protein_g_kg: row.get(2)?, fat_g_kg: row.get(3)?, rate_percent_week: row.get(4)?,
            started_on: row.get(5)?, prior_mean: row.get(6)?, prior_sd: row.get(7)?, target_weight_kg: row.get(8)? })).optional()
}

#[derive(Clone, Copy)]
pub enum ProgramStart<'a> {
    /// Undated configuration binds to earliest recorded coverage, if present.
    RecordedCoverage,
    /// A confirmed chronological boundary freezes a fresh prior and closes
    /// the preceding program. Neither clock nor coverage chooses this date.
    Confirmed {
        started_on: &'a str,
        prior: tracker_core::expenditure::Prior,
        target_weight_kg: Option<f64>,
    },
}

#[derive(Clone, Copy)]
pub struct ProgramInput<'a> {
    pub user_id: &'a str,
    pub rate_kg_week: Option<f64>,
    pub rate_percent_week: Option<f64>,
    pub protein_g_kg: f64,
    pub fat_g_kg: f64,
    pub start: ProgramStart<'a>,
}

impl<'a> ProgramInput<'a> {
    pub fn configuration(
        user_id: &'a str,
        rate_kg_week: Option<f64>,
        rate_percent_week: Option<f64>,
        protein_g_kg: f64,
        fat_g_kg: f64,
    ) -> Self {
        Self {
            user_id,
            rate_kg_week,
            rate_percent_week,
            protein_g_kg,
            fat_g_kg,
            start: ProgramStart::RecordedCoverage,
        }
    }
}

/// One operation with explicit configuration-versus-boundary policy. Preserve
/// canonical stored intervals, historical priors, identity and saved targets.
pub fn start_program(conn: &mut Connection, input: &ProgramInput<'_>) -> Result<String> {
    let ProgramInput {
        user_id,
        rate_kg_week,
        rate_percent_week,
        protein_g_kg,
        fat_g_kg,
        start,
    } = *input;
    if rate_kg_week.is_some() == rate_percent_week.is_some() {
        return Err(Error::InvalidParameterName("program".into()));
    }
    let (started_on, prior, target_weight_kg) = match start {
        ProgramStart::RecordedCoverage => (None, None, None),
        ProgramStart::Confirmed {
            started_on,
            prior,
            target_weight_kg,
        } => {
            if chrono::NaiveDate::parse_from_str(started_on, "%Y-%m-%d").is_err()
                || started_on <= "0001-01-01"
                || tracker_core::expenditure::Prior::new(prior.mean, prior.sd).is_none()
            {
                return Err(Error::InvalidParameterName("program".into()));
            }
            (Some(started_on), Some(prior), target_weight_kg)
        }
    };
    let rate_kg_week = rate_kg_week.unwrap_or(0.0);
    if [rate_kg_week, protein_g_kg, fat_g_kg]
        .iter()
        .any(|v| !v.is_finite())
        || rate_percent_week.is_some_and(|v| !v.is_finite())
        || target_weight_kg.is_some_and(|v| !v.is_finite() || v <= 0.0)
        || protein_g_kg < 0.0
        || fat_g_kg < 0.0
    {
        return Err(Error::InvalidParameterName("goal".into()));
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let previous = current(&tx, user_id)?;
    if let Some(start) = started_on {
        if previous
            .as_ref()
            .and_then(|g| g.started_on.as_deref())
            .is_some_and(|date| date >= start)
        {
            return Err(Error::InvalidParameterName(
                "New program must start after the current program's start date".into(),
            ));
        }
        tx.execute(
            "UPDATE goals SET ended_on=date(?2,'-1 day'),
            updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
            WHERE user_id=?1 AND superseded=0 AND deleted_at IS NULL
              AND ended_on IS NULL AND started_on IS NOT NULL",
            params![user_id, start],
        )?;
    }
    // A configuration replacement retains identity and saved targets without
    // pretending the superseded version occupied a backwards/zero-day interval.
    tx.execute(
        "UPDATE goals SET superseded=1,started_on=NULL,ended_on=NULL,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
        WHERE user_id=?1 AND superseded=0 AND deleted_at IS NULL AND ended_on IS NULL",
        [user_id],
    )?;
    let coverage = crate::programs::first_recorded_day(&tx, user_id)?;
    let started_on = started_on.or(coverage.as_deref());
    let id = Uuid::now_v7().to_string();
    tx.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,rate_percent_week,started_on,prior_mean,prior_sd,target_weight_kg)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,rate_percent_week,
            started_on,prior.map(|p| p.mean),prior.map(|p| p.sd),target_weight_kg])?;
    tx.commit()?;
    Ok(id)
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeeklyTarget {
    pub week_start: String,
    pub calories: f64,
    pub protein_g: f64,
    pub fat_g: f64,
    pub carbohydrate_g: f64,
    pub fibre_g: f64,
}

/// Compute and persist a historical week-boundary check-in. Repeating it
/// updates only this program's target, preserving other programs/weeks.
#[derive(Clone, Copy)]
pub struct CheckInInput<'a> {
    pub user_id: &'a str,
    pub week_start: &'a str,
    pub as_of: &'a str,
    pub expenditure_kcal: f64,
    pub trend_kg: f64,
}

impl<'a> CheckInInput<'a> {
    /// Historical confirmation uses the week boundary; current-week callers
    /// name their calculation date explicitly without borrowing later evidence.
    pub fn boundary(
        user_id: &'a str,
        week_start: &'a str,
        expenditure_kcal: f64,
        trend_kg: f64,
    ) -> Self {
        Self {
            user_id,
            week_start,
            as_of: week_start,
            expenditure_kcal,
            trend_kg,
        }
    }
}

/// A program's calculated weekly target, before it is saved.
#[derive(Debug, PartialEq)]
pub struct Suggestion {
    pub goal_id: String,
    pub target: WeeklyTarget,
}

/// Compute and persist a check-in target for the program on the calculation date.
pub fn check_in(conn: &Connection, input: &CheckInInput<'_>) -> Result<WeeklyTarget> {
    let suggestion = suggest(conn, input)?;
    save_target(conn, input.user_id, &suggestion.goal_id, &suggestion.target)?;
    Ok(suggestion.target)
}

/// Select the program on the calculation date, even after the week boundary.
/// Nothing is saved.
pub fn suggest(conn: &Connection, input: &CheckInInput<'_>) -> Result<Suggestion> {
    let CheckInInput {
        user_id,
        week_start,
        as_of,
        expenditure_kcal,
        trend_kg,
    } = *input;
    let goal = crate::programs::for_date(conn, user_id, as_of)?
        .and_then(|p| p.goal)
        .ok_or(Error::QueryReturnedNoRows)?;
    let rate_kg_week = goal
        .rate_percent_week
        .map_or(goal.rate_kg_week, |percent| trend_kg * percent / 100.0);
    let Targets {
        calories,
        protein_g,
        fat_g,
        carbohydrate_g,
        fibre_g,
    } = tracker_core::targets::weekly_targets(
        expenditure_kcal,
        rate_kg_week,
        trend_kg,
        MacroStrategy {
            protein_g_per_kg: goal.protein_g_kg,
            fat_g_per_kg: goal.fat_g_kg,
            ..MacroStrategy::default()
        },
    )
    .ok_or_else(|| Error::InvalidParameterName("unachievable target".into()))?;
    Ok(Suggestion {
        goal_id: goal.id,
        target: WeeklyTarget {
            week_start: week_start.into(),
            calories,
            protein_g,
            fat_g,
            carbohydrate_g,
            fibre_g,
        },
    })
}

/// Whether a weekly check-in suggestion replaced the earlier targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Accepted,
    Rejected,
}

impl Decision {
    fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
        }
    }
}

/// Daily calorie and macro amounts compared in check-in history.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Macros {
    pub calories: f64,
    pub protein_g: f64,
    pub fat_g: f64,
    pub carbohydrate_g: f64,
}

impl From<&WeeklyTarget> for Macros {
    fn from(target: &WeeklyTarget) -> Self {
        Self {
            calories: target.calories,
            protein_g: target.protein_g,
            fat_g: target.fat_g,
            carbohydrate_g: target.carbohydrate_g,
        }
    }
}

/// A program's check-in decision for one week: what was suggested and the
/// targets in effect before it (unknown when there were none).
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct CheckInDecision {
    pub goal_id: String,
    pub week_start: String,
    pub decided_on: String,
    pub decision: Decision,
    pub suggested: Macros,
    pub previous: Option<Macros>,
}

/// Macros stored in four consecutive columns from `first`, if recorded.
fn macros_at(row: &rusqlite::Row<'_>, first: usize) -> Result<Option<Macros>> {
    row.get::<_, Option<f64>>(first)?
        .map(|calories| {
            Ok(Macros {
                calories,
                protein_g: row.get(first + 1)?,
                fat_g: row.get(first + 2)?,
                carbohydrate_g: row.get(first + 3)?,
            })
        })
        .transpose()
}

struct DecisionRecord<'a> {
    decision: Decision,
    decided_on: &'a str,
    suggested: Macros,
    previous: Option<Macros>,
}

/// Save a program's target for its week, replacing any earlier one.
pub fn save_target(
    conn: &Connection,
    user_id: &str,
    goal_id: &str,
    target: &WeeklyTarget,
) -> Result<()> {
    upsert_target(conn, user_id, goal_id, target, None)
}

/// Save the week's targets after a decision on `suggestion`: accepting
/// applies it, rejecting keeps `previous` for this week. Repeating the
/// check-in replaces the week's decision.
pub fn decide(
    conn: &Connection,
    user_id: &str,
    suggestion: &Suggestion,
    previous: Option<&WeeklyTarget>,
    decision: Decision,
    decided_on: &str,
) -> Result<WeeklyTarget> {
    let applied = match decision {
        Decision::Accepted => suggestion.target.clone(),
        Decision::Rejected => WeeklyTarget {
            week_start: suggestion.target.week_start.clone(),
            ..previous
                .ok_or_else(|| Error::InvalidParameterName("no previous target".into()))?
                .clone()
        },
    };
    let record = DecisionRecord {
        decision,
        decided_on,
        suggested: (&suggestion.target).into(),
        previous: previous.map(Macros::from),
    };
    upsert_target(conn, user_id, &suggestion.goal_id, &applied, Some(&record))?;
    Ok(applied)
}

fn upsert_target(
    conn: &Connection,
    user_id: &str,
    goal_id: &str,
    target: &WeeklyTarget,
    record: Option<&DecisionRecord<'_>>,
) -> Result<()> {
    let WeeklyTarget {
        week_start,
        calories,
        protein_g,
        fat_g,
        carbohydrate_g,
        fibre_g,
    } = target;
    let suggested = record.map(|r| r.suggested);
    let previous = record.and_then(|r| r.previous);
    conn.execute("INSERT INTO targets(id,user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g,
          decision,decided_on,suggested_calories,suggested_protein_g,suggested_fat_g,suggested_carbohydrate_g,
          previous_calories,previous_protein_g,previous_fat_g,previous_carbohydrate_g)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
        ON CONFLICT(user_id,goal_id,week_start) DO UPDATE SET
        calories=excluded.calories, protein_g=excluded.protein_g, fat_g=excluded.fat_g,
        carbohydrate_g=excluded.carbohydrate_g, fibre_g=excluded.fibre_g,
        decision=excluded.decision, decided_on=excluded.decided_on,
        suggested_calories=excluded.suggested_calories, suggested_protein_g=excluded.suggested_protein_g,
        suggested_fat_g=excluded.suggested_fat_g, suggested_carbohydrate_g=excluded.suggested_carbohydrate_g,
        previous_calories=excluded.previous_calories, previous_protein_g=excluded.previous_protein_g,
        previous_fat_g=excluded.previous_fat_g, previous_carbohydrate_g=excluded.previous_carbohydrate_g,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), deleted_at=NULL",
        params![Uuid::now_v7().to_string(),user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g,
            record.map(|r| r.decision.as_str()),record.map(|r| r.decided_on),
            suggested.map(|m| m.calories),suggested.map(|m| m.protein_g),suggested.map(|m| m.fat_g),suggested.map(|m| m.carbohydrate_g),
            previous.map(|m| m.calories),previous.map(|m| m.protein_g),previous.map(|m| m.fat_g),previous.map(|m| m.carbohydrate_g)])?;
    Ok(())
}

/// Every saved check-in decision, newest week first. Retired programs'
/// check-ins and confirmations without a recorded decision are omitted.
pub fn decisions(conn: &Connection, user_id: &str) -> Result<Vec<CheckInDecision>> {
    let invalid = |column: usize, name: &str| {
        Error::InvalidColumnType(column, name.into(), rusqlite::types::Type::Null)
    };
    conn.prepare(
        "SELECT goal_id,week_start,decided_on,decision,
          suggested_calories,suggested_protein_g,suggested_fat_g,suggested_carbohydrate_g,
          previous_calories,previous_protein_g,previous_fat_g,previous_carbohydrate_g
        FROM targets WHERE user_id=?1 AND deleted_at IS NULL AND decision IS NOT NULL
        ORDER BY week_start DESC, decided_on DESC, updated_at DESC",
    )?
    .query_map([user_id], |row| {
        let decision = match row.get_ref(3)?.as_str()? {
            "accepted" => Decision::Accepted,
            "rejected" => Decision::Rejected,
            _ => return Err(invalid(3, "decision")),
        };
        Ok(CheckInDecision {
            goal_id: row.get(0)?,
            week_start: row.get(1)?,
            decided_on: row.get(2)?,
            decision,
            suggested: macros_at(row, 4)?.ok_or_else(|| invalid(4, "suggested_calories"))?,
            previous: macros_at(row, 8)?,
        })
    })?
    .collect()
}

/// Most recently updated target for a week. Date-specific diary/report
/// callers must use `for_program_week` with the program covering their date.
pub fn for_week(conn: &Connection, user_id: &str, monday: &str) -> Result<Option<WeeklyTarget>> {
    find_week_target(conn, user_id, monday, None)
}

/// Return only the requested program's confirmed target for this week.
pub fn for_program_week(
    conn: &Connection,
    user_id: &str,
    goal_id: &str,
    week_start: &str,
) -> Result<Option<WeeklyTarget>> {
    find_week_target(conn, user_id, week_start, Some(goal_id))
}

fn find_week_target(
    conn: &Connection,
    user_id: &str,
    week_start: &str,
    goal_id: Option<&str>,
) -> Result<Option<WeeklyTarget>> {
    conn.query_row(
        "SELECT week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g FROM targets
        WHERE user_id=?1 AND week_start=?2 AND (?3 IS NULL OR goal_id=?3) AND deleted_at IS NULL
         ORDER BY updated_at DESC, id DESC LIMIT 1",
        params![user_id, week_start, goal_id],
        |row| {
            Ok(WeeklyTarget {
                week_start: row.get(0)?,
                calories: row.get(1)?,
                protein_g: row.get(2)?,
                fat_g: row.get(3)?,
                carbohydrate_g: row.get(4)?,
                fibre_g: row.get(5)?,
            })
        },
    )
    .optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn program_targets_are_validated_and_preserved_in_history() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let prior = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
        for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                start_program(
                    &mut conn,
                    &ProgramInput {
                        start: ProgramStart::Confirmed {
                            started_on: "2026-01-01",
                            prior: prior,
                            target_weight_kg: Some(invalid)
                        },
                        ..ProgramInput::configuration("user", Some(-0.5), None, 1.5, 0.8)
                    }
                )
                .is_err()
            );
            assert!(current(&conn, "user").unwrap().is_none());
        }
        start_program(
            &mut conn,
            &ProgramInput {
                start: ProgramStart::Confirmed {
                    started_on: "2026-01-01",
                    prior: prior,
                    target_weight_kg: Some(70.0),
                },
                ..ProgramInput::configuration("user", Some(-0.5), None, 1.5, 0.8)
            },
        )
        .unwrap();
        assert_eq!(
            current(&conn, "user").unwrap().unwrap().target_weight_kg,
            Some(70.0)
        );
        start_program(
            &mut conn,
            &ProgramInput {
                start: ProgramStart::Confirmed {
                    started_on: "2026-02-01",
                    prior: prior,
                    target_weight_kg: Some(72.0),
                },
                ..ProgramInput::configuration("user", Some(0.0), None, 1.5, 0.8)
            },
        )
        .unwrap();
        let history = crate::programs::timeline(&conn, "user", "2026-02-02").unwrap();
        assert_eq!(
            history[0].goal.as_ref().unwrap().target_weight_kg,
            Some(70.0)
        );
        assert_eq!(
            history[1].goal.as_ref().unwrap().target_weight_kg,
            Some(72.0)
        );
    }

    #[test]
    fn check_in_decisions_apply_or_keep_targets_and_are_listed() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
            VALUES ('first','user','2026-01-01T12:00:00Z','2026-01-01','UTC',80)",
            [],
        )
        .unwrap();
        let goal = start_program(
            &mut conn,
            &ProgramInput::configuration("user", Some(-0.5), None, 1.5, 0.8),
        )
        .unwrap();
        let input = CheckInInput {
            as_of: "2026-01-07",
            ..CheckInInput::boundary("user", "2026-01-05", 2500.0, 80.0)
        };
        let suggestion = suggest(&conn, &input).unwrap();
        assert_eq!(suggestion.goal_id, goal);
        assert_eq!(suggestion.target.calories, 1950.0);
        // Suggesting saves nothing.
        assert_eq!(for_week(&conn, "user", "2026-01-05").unwrap(), None);
        let previous = WeeklyTarget {
            week_start: "2025-12-29".into(),
            calories: 2200.0,
            protein_g: 120.0,
            fat_g: 64.0,
            carbohydrate_g: 286.0,
            fibre_g: 30.8,
        };
        assert!(
            decide(
                &conn,
                "user",
                &suggestion,
                None,
                Decision::Rejected,
                "2026-01-07"
            )
            .is_err()
        );
        let kept = decide(
            &conn,
            "user",
            &suggestion,
            Some(&previous),
            Decision::Rejected,
            "2026-01-07",
        )
        .unwrap();
        assert_eq!(kept.week_start, "2026-01-05");
        assert_eq!(kept.calories, 2200.0);
        assert_eq!(for_week(&conn, "user", "2026-01-05").unwrap(), Some(kept));
        let expected = CheckInDecision {
            goal_id: goal.clone(),
            week_start: "2026-01-05".into(),
            decided_on: "2026-01-07".into(),
            decision: Decision::Rejected,
            suggested: (&suggestion.target).into(),
            previous: Some((&previous).into()),
        };
        assert_eq!(decisions(&conn, "user").unwrap(), vec![expected]);
        // Repeating the check-in replaces the week's decision.
        let accepted = decide(
            &conn,
            "user",
            &suggestion,
            Some(&previous),
            Decision::Accepted,
            "2026-01-08",
        )
        .unwrap();
        assert_eq!(accepted, suggestion.target);
        let listed = decisions(&conn, "user").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].decision, Decision::Accepted);
        assert_eq!(listed[0].decided_on, "2026-01-08");
        // A plain save is not a decision.
        save_target(&conn, "user", &goal, &suggestion.target).unwrap();
        assert!(decisions(&conn, "user").unwrap().is_empty());
    }

    #[test]
    fn goal_changes_preserve_weekly_history() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
            VALUES ('first','user','2026-01-01T12:00:00Z','2026-01-01','UTC',80)",
            [],
        )
        .unwrap();
        let first_id = start_program(
            &mut conn,
            &ProgramInput::configuration("user", Some(-0.5), None, 1.5, 0.8),
        )
        .unwrap();
        let first = check_in(
            &conn,
            &CheckInInput::boundary("user", "2026-01-05", 2500.0, 80.0),
        )
        .unwrap();
        assert_eq!(first.calories, 1950.0);
        start_program(
            &mut conn,
            &ProgramInput::configuration("user", Some(0.0), None, 1.5, 0.8),
        )
        .unwrap();
        assert_ne!(current(&conn, "user").unwrap().unwrap().id, first_id);
        assert_eq!(for_week(&conn, "user", "2026-01-05").unwrap(), Some(first));
        assert_eq!(
            check_in(
                &conn,
                &CheckInInput::boundary("user", "2026-01-12", 2500.0, 80.0)
            )
            .unwrap()
            .calories,
            2500.0
        );
        start_program(
            &mut conn,
            &ProgramInput::configuration("user", None, Some(-0.5), 1.5, 0.8),
        )
        .unwrap();
        let percentage = check_in(
            &conn,
            &CheckInInput::boundary("user", "2026-01-19", 2500.0, 80.0),
        )
        .unwrap();
        assert_eq!(percentage.calories, 2060.0);
        assert_eq!(
            current(&conn, "user").unwrap().unwrap().rate_percent_week,
            Some(-0.5)
        );
    }
}
