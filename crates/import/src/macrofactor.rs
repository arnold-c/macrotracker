//! MacroFactor export files (`data/MacroFactor-*.xlsx`, `*.csv`).

use calamine::{DataType, Reader, open_workbook_auto};
use std::path::Path;
use tracker_db::{
    goals, historical_targets, profile, reference_expenditure,
    rusqlite::{Connection, OptionalExtension, params},
    summary, weigh_ins,
};

/// A sheet's name, its header row and its number of data rows.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetSummary {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: usize,
}

/// Summarises every sheet in a workbook: name, header row, row count.
pub fn summarise_workbook(path: &Path) -> Result<Vec<SheetSummary>, calamine::Error> {
    let mut workbook = open_workbook_auto(path)?;
    let names = workbook.sheet_names().to_vec();
    names
        .into_iter()
        .map(|name| {
            let range = workbook.worksheet_range(&name)?;
            let mut rows = range.rows();
            let headers = rows
                .next()
                .map(|row| row.iter().map(ToString::to_string).collect())
                .unwrap_or_default();
            Ok(SheetSummary {
                name,
                headers,
                rows: rows.count(),
            })
        })
        .collect()
}

/// Import the profile only when the user has not edited one locally.
/// The source's "Mostly Sedentary" level seeds the formula with 1.2;
/// other labels require an explicit mapping rather than a silent guess.
pub fn import_profile(
    conn: &Connection,
    path: &Path,
    user_id: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    if profile::get(conn, user_id)?.is_some() {
        return Ok(false);
    }
    let mut workbook = open_workbook_auto(path)?;
    let range = workbook.worksheet_range("User Profile")?;
    let mut rows = range.rows();
    let headers = rows.next().ok_or("missing User Profile headers")?;
    let row = rows.next().ok_or("missing User Profile data")?;
    let field = |name| -> Result<&calamine::Data, Box<dyn std::error::Error>> {
        let index = headers
            .iter()
            .position(|cell| cell.get_string() == Some(name))
            .ok_or_else(|| format!("missing profile column: {name}"))?;
        row.get(index)
            .ok_or_else(|| format!("missing profile value: {name}").into())
    };
    let sex = match field("Sex")?.get_string() {
        Some("Male") => "male",
        Some("Female") => "female",
        _ => return Err("unknown formula sex in profile".into()),
    };
    let birthday = field("Birthday")?.get_string().ok_or("missing birthday")?;
    let height_cm = field("Height (cm)")?.as_f64().ok_or("missing height")?;
    let activity_factor = match field("Basic Activity Level")?.get_string() {
        Some("Mostly Sedentary") => 1.2,
        _ => return Err("unmapped MacroFactor activity level".into()),
    };
    profile::save(
        conn,
        user_id,
        &profile::Profile {
            formula_sex: sex.into(),
            birth_date: birthday.into(),
            height_cm,
            activity_factor,
        },
    )?;
    Ok(true)
}

/// Import the active MacroFactor goal once. Its rate is a positive
/// magnitude on export; loss is converted to a negative weekly percent.
pub fn import_goal(
    conn: &mut Connection,
    path: &Path,
    user_id: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    if goals::current(conn, user_id)?.is_some() {
        return Ok(false);
    }
    let mut workbook = open_workbook_auto(path)?;
    let range = workbook.worksheet_range("Weight Goals")?;
    let mut rows = range.rows();
    let headers = rows.next().ok_or("missing Weight Goals headers")?;
    let row = rows.next().ok_or("missing Weight Goals data")?;
    let field = |name| -> Result<&calamine::Data, Box<dyn std::error::Error>> {
        let index = headers
            .iter()
            .position(|cell| cell.get_string() == Some(name))
            .ok_or_else(|| format!("missing goal column: {name}"))?;
        row.get(index)
            .ok_or_else(|| format!("missing goal value: {name}").into())
    };
    let rate = field("Goal Rate per Week (%)")?
        .as_f64()
        .ok_or("missing goal rate")?;
    if !rate.is_finite() || rate < 0.0 {
        return Err("invalid goal rate".into());
    }
    let signed = match field("Goal")?.get_string() {
        Some("Weight Loss") => -rate,
        Some("Weight Gain") => rate,
        Some("Weight Maintenance") => 0.0,
        _ => return Err("unrecognised weight goal".into()),
    };
    goals::set_percent_goal(conn, user_id, signed, 1.5, 0.8)?;
    Ok(true)
}

/// Preserve each weekday-specific target from every program update,
/// without forcing it into this app's single-target-per-week model.
pub fn import_program_targets(
    conn: &mut Connection,
    path: &Path,
    user_id: &str,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut workbook = open_workbook_auto(path)?;
    let range = workbook.worksheet_range("Nutrition Program Settings")?;
    let mut rows = range.rows();
    let headers = rows
        .next()
        .ok_or("missing Nutrition Program Settings headers")?;
    let column = |name| {
        headers
            .iter()
            .position(|cell| cell.get_string() == Some(name))
            .ok_or_else(|| format!("missing program column: {name}"))
    };
    let (date, weekday, calories, fat, protein, carbs, expenditure) = (
        column("Program Update Date")?,
        column("Program Weekday")?,
        column("Calories (kcal)")?,
        column("Fat (g)")?,
        column("Protein (g)")?,
        column("Carbs (g)")?,
        column("Expenditure (kcal)")?,
    );
    let tx = conn.transaction()?;
    let mut count = 0;
    for row in rows {
        let field = |index| row.get(index).ok_or("short program target row");
        let program_date = field(date)?
            .get_string()
            .ok_or("invalid program update date")?;
        let weekday = match field(weekday)?.get_string() {
            Some("Monday") => 0,
            Some("Tuesday") => 1,
            Some("Wednesday") => 2,
            Some("Thursday") => 3,
            Some("Friday") => 4,
            Some("Saturday") => 5,
            Some("Sunday") => 6,
            _ => return Err("invalid program weekday".into()),
        };
        let value = |index| -> Result<f64, Box<dyn std::error::Error>> {
            field(index)?
                .as_f64()
                .ok_or_else(|| "missing target value".into())
        };
        historical_targets::save(
            &tx,
            user_id,
            &historical_targets::HistoricalTarget {
                program_date: program_date.into(),
                weekday,
                calories: value(calories)?,
                fat_g: value(fat)?,
                protein_g: value(protein)?,
                carbohydrate_g: value(carbs)?,
                expenditure_kcal: field(expenditure)?.as_f64(),
            },
        )?;
        count += 1;
    }
    tx.commit()?;
    Ok(count)
}

/// Import date-only historical measurements. MacroFactor exports no time
/// or time zone for weigh-ins: use noon UTC as a synthetic timestamp and
/// preserve the workbook date as the authoritative local day. Reimports
/// skip the same synthetic measurement without merging same-day user data.
pub fn import_scale_weights(
    conn: &mut Connection,
    path: &Path,
    user_id: &str,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut workbook = open_workbook_auto(path)?;
    let range = workbook.worksheet_range("Scale Weight")?;
    let mut rows = range.rows();
    let headers = rows.next().ok_or("missing Scale Weight headers")?;
    let date_index = headers
        .iter()
        .position(|cell| cell.get_string() == Some("Date"))
        .ok_or("missing Date column")?;
    let kg_index = headers
        .iter()
        .position(|cell| cell.get_string() == Some("Weight (kg)"))
        .ok_or("missing Weight (kg) column")?;
    let tx = conn.transaction()?;
    let mut imported = 0;
    for row in rows {
        let Some(date) = row.get(date_index).and_then(DataType::as_date) else {
            continue;
        };
        let Some(kg) = row.get(kg_index).and_then(DataType::as_f64) else {
            continue;
        };
        if !kg.is_finite() || kg <= 0.0 {
            continue;
        }
        let local_date = date.to_string();
        let measured_at = format!("{local_date}T12:00:00Z");
        let exists: Option<String> = tx.query_row(
            "SELECT id FROM weigh_ins WHERE user_id = ?1 AND measured_at = ?2 AND time_zone = 'UTC'
             LIMIT 1", params![user_id, measured_at], |row| row.get(0)).optional()?;
        if exists.is_some() {
            continue;
        }
        weigh_ins::add(
            &tx,
            &weigh_ins::NewWeighIn {
                user_id,
                measured_at: &measured_at,
                local_date: &local_date,
                time_zone: "UTC",
                kg,
            },
        )?;
        imported += 1;
    }
    tx.commit()?;
    Ok(imported)
}

/// Preserve explicit partial-logging flags. Only "Yes" means incomplete;
/// "No" marks a fully logged day even if no entries survive import.
pub fn import_partial_logging(
    conn: &mut Connection,
    path: &Path,
    user_id: &str,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut workbook = open_workbook_auto(path)?;
    let range = workbook.worksheet_range("Partial Logging")?;
    let tx = conn.transaction()?;
    let mut incomplete = 0;
    for row in range.rows().skip(1) {
        let Some(date) = row.first().and_then(DataType::get_string) else {
            continue;
        };
        let complete = match row.get(1).and_then(DataType::get_string) {
            Some("Yes") => {
                incomplete += 1;
                false
            }
            Some("No") => true,
            _ => return Err("unrecognised Partial Logging flag".into()),
        };
        summary::set_complete(&tx, user_id, date, complete)?;
    }
    tx.commit()?;
    Ok(incomplete)
}

/// Import the exported daily expenditure for visual comparison only.
/// It is never used to seed or update the application's inference.
pub fn import_reference_expenditure(
    conn: &mut Connection,
    path: &Path,
    user_id: &str,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut workbook = open_workbook_auto(path)?;
    let sheet = workbook.worksheet_range("Expenditure")?;
    let tx = conn.transaction()?;
    let mut count = 0;
    for row in sheet.rows().skip(1) {
        let (Some(date), Some(kcal)) = (
            row.first().and_then(DataType::as_date),
            row.get(1).and_then(DataType::as_f64),
        ) else {
            continue;
        };
        if !kcal.is_finite() || kcal <= 0.0 {
            continue;
        }
        reference_expenditure::save(&tx, user_id, &date.to_string(), kcal)?;
        count += 1;
    }
    tx.commit()?;
    Ok(count)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrendComparison {
    pub overlapping_days: usize,
    pub mean_absolute_error_kg: f64,
}

/// Compare our sparse-weight EWMA against MacroFactor's exported daily
/// trend on overlapping dates. The methods need not match exactly; this
/// measures how far apart they are before choosing a smoothing constant.
pub fn compare_trend(
    path: &Path,
    alpha: f64,
) -> Result<TrendComparison, Box<dyn std::error::Error>> {
    let mut workbook = open_workbook_auto(path)?;
    let weights = workbook.worksheet_range("Scale Weight")?;
    let observations: Vec<_> = weights
        .rows()
        .skip(1)
        .filter_map(|row| {
            let day = row.first()?.as_date()?;
            let kg = row.get(1)?.as_f64()?;
            Some(tracker_core::trend::WeighIn {
                day: chrono::Datelike::num_days_from_ce(&day),
                kg,
            })
        })
        .collect();
    let calculated = tracker_core::trend::trend_weights(&observations, alpha)
        .ok_or("invalid weigh-ins or smoothing alpha")?;
    let by_day: std::collections::HashMap<_, _> = calculated
        .into_iter()
        .map(|point| (point.day, point.kg))
        .collect();
    let reference = workbook.worksheet_range("Weight Trend")?;
    let errors: Vec<_> = reference
        .rows()
        .skip(1)
        .filter_map(|row| {
            let day = chrono::Datelike::num_days_from_ce(&row.first()?.as_date()?);
            let kg = row.get(1)?.as_f64()?;
            Some((by_day.get(&day)? - kg).abs())
        })
        .collect();
    if errors.is_empty() {
        return Err("no overlapping trend dates".into());
    }
    Ok(TrendComparison {
        overlapping_days: errors.len(),
        mean_absolute_error_kg: errors.iter().sum::<f64>() / errors.len() as f64,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExpenditureComparison {
    pub overlapping_days: usize,
    pub mean_absolute_error_kcal: f64,
}

/// Compare the new posterior mean with the daily MacroFactor reference.
pub fn compare_expenditure(
    path: &Path,
    prior: tracker_core::expenditure::Prior,
) -> Result<ExpenditureComparison, Box<dyn std::error::Error>> {
    use std::collections::{HashMap, HashSet};
    let mut workbook = open_workbook_auto(path)?;
    let partial = workbook.worksheet_range("Partial Logging")?;
    let incomplete: HashSet<_> = partial
        .rows()
        .skip(1)
        .filter_map(|row| {
            (row.get(1)?.get_string()? == "Yes")
                .then(|| row.first()?.get_string().map(str::to_owned))
                .flatten()
        })
        .collect();
    let calories = workbook.worksheet_range("Calories & Macros")?;
    let intake: HashMap<_, _> = calories
        .rows()
        .skip(1)
        .filter_map(|row| {
            let date = row.first()?.as_date()?;
            let kcal = row.get(1)?.as_f64()?;
            (!incomplete.contains(&date.to_string()))
                .then_some((chrono::Datelike::num_days_from_ce(&date), kcal))
        })
        .collect();
    let weights = workbook.worksheet_range("Scale Weight")?;
    let measured: Vec<_> = weights
        .rows()
        .skip(1)
        .filter_map(|row| {
            Some(tracker_core::trend::WeighIn {
                day: chrono::Datelike::num_days_from_ce(&row.first()?.as_date()?),
                kg: row.get(1)?.as_f64()?,
            })
        })
        .collect();
    let mut weights_by_day = std::collections::BTreeMap::<i32, (f64, usize)>::new();
    for weight in &measured {
        let entry = weights_by_day.entry(weight.day).or_insert((0.0, 0));
        entry.0 += weight.kg;
        entry.1 += 1;
    }
    let first = *weights_by_day.keys().next().ok_or("no scale weight")?;
    let last = *weights_by_day.keys().next_back().unwrap();
    let reference = workbook.worksheet_range("Expenditure")?;
    let reference: HashMap<_, _> = reference
        .rows()
        .skip(1)
        .filter_map(|row| {
            Some((
                chrono::Datelike::num_days_from_ce(&row.first()?.as_date()?),
                row.get(1)?.as_f64()?,
            ))
        })
        .collect();
    let days: Vec<_> = (first..=last)
        .map(|day| tracker_core::expenditure::Day {
            day,
            weight_kg: weights_by_day
                .get(&day)
                .map(|(sum, count)| sum / *count as f64),
            intake_kcal: intake.get(&day).copied(),
        })
        .collect();
    let initial_kg =
        weights_by_day.get(&first).unwrap().0 / weights_by_day.get(&first).unwrap().1 as f64;
    let posterior = tracker_core::expenditure::infer(&days, prior, initial_kg)
        .ok_or("invalid inference inputs")?;
    let errors: Vec<_> = days
        .iter()
        .zip(posterior)
        .filter_map(|(day, point)| {
            point
                .updated
                .then_some(point.mean)
                .and_then(|mean| reference.get(&day.day).map(|value| (mean - value).abs()))
        })
        .collect();
    if errors.is_empty() {
        return Err("no overlapping expenditure dates".into());
    }
    Ok(ExpenditureComparison {
        overlapping_days: errors.len(),
        mean_absolute_error_kcal: errors.iter().sum::<f64>() / errors.len() as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn imports_scale_weight_once() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(import_scale_weights(&mut conn, &path, "user").unwrap(), 412);
        assert_eq!(import_scale_weights(&mut conn, &path, "user").unwrap(), 0);
        assert_eq!(weigh_ins::list(&conn, "user").unwrap().len(), 412);
    }

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn imports_partial_logging_flags() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(import_partial_logging(&mut conn, &path, "user").unwrap(), 7);
        assert!(
            !summary::for_day(&conn, "user", "2024-12-18")
                .unwrap()
                .logged
        );
        assert!(
            summary::for_day(&conn, "user", "2024-12-20")
                .unwrap()
                .logged
        );
    }

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn imports_reference_separately_from_inference() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let imported = import_reference_expenditure(&mut conn, &path, "user").unwrap();
        assert!(imported > 100);
        assert_eq!(
            import_reference_expenditure(&mut conn, &path, "user").unwrap(),
            imported
        );
        assert_eq!(
            reference_expenditure::through(&conn, "user", "9999-12-31")
                .unwrap()
                .len(),
            imported
        );
    }

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn compares_expenditure_with_export() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let comparison = compare_expenditure(
            &path,
            tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap(),
        )
        .unwrap();
        println!("Bayesian inference: {comparison:?}");
        assert!(comparison.overlapping_days > 100);
        assert!(comparison.mean_absolute_error_kcal.is_finite());
    }

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn compares_trend_with_export() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let comparison = compare_trend(&path, 0.1).unwrap();
        println!("{comparison:?}");
        assert!(comparison.overlapping_days > 400);
        assert!(comparison.mean_absolute_error_kg.is_finite());
    }

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn imports_profile_once() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert!(import_profile(&conn, &path, "user").unwrap());
        assert!(!import_profile(&conn, &path, "user").unwrap());
    }

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn imports_percentage_goal_once() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert!(import_goal(&mut conn, &path, "user").unwrap());
        assert_eq!(
            goals::current(&conn, "user")
                .unwrap()
                .unwrap()
                .rate_percent_week,
            Some(-0.5)
        );
        assert!(!import_goal(&mut conn, &path, "user").unwrap());
    }

    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn imports_weekday_specific_targets() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|e| e == "xlsx"))
            .unwrap();
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(
            import_program_targets(&mut conn, &path, "user").unwrap(),
            525
        );
        let count: i64 = conn
            .query_row("SELECT count(*) FROM historical_targets", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 525);
        assert_eq!(
            import_program_targets(&mut conn, &path, "user").unwrap(),
            525
        );
    }

    /// Spike: prints the structure of the local export.
    /// Run with `cargo test -p tracker-import -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a local MacroFactor export in data/"]
    fn print_local_workbook_structure() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let path = std::fs::read_dir(&data)
            .expect("data/ exists")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                let name = path.file_name().unwrap().to_string_lossy();
                name.starts_with("MacroFactor-") && name.ends_with(".xlsx")
            })
            .expect("a MacroFactor-*.xlsx in data/");
        for sheet in summarise_workbook(&path).expect("readable workbook") {
            println!(
                "## {} ({} rows)\n{:?}\n",
                sheet.name, sheet.rows, sheet.headers
            );
        }
    }
}
