//! Command-line entry point for local data imports.

use std::{error::Error, path::Path};

fn run(args: &[String]) -> Result<String, Box<dyn Error>> {
    match args {
        [command, workbook, database, user_id] if command == "macrofactor"
            && workbook.ends_with(".xlsx") && !user_id.is_empty() => {
            let mut conn = tracker_db::open(Path::new(database))?;
            conn.execute("INSERT OR IGNORE INTO users(id) VALUES (?1)", [user_id])?;
            let path = Path::new(workbook);
            let profile = tracker_import::macrofactor::import_profile(&conn, path, user_id)?;
            let weigh_ins = tracker_import::macrofactor::import_scale_weights(&mut conn, path, user_id)?;
            let incomplete_days = tracker_import::macrofactor::import_partial_logging(&mut conn, path, user_id)?;
            let targets = tracker_import::macrofactor::import_program_targets(&mut conn, path, user_id)?;
            let reference = tracker_import::macrofactor::import_reference_expenditure(&mut conn, path, user_id)?;
            let goal = tracker_import::macrofactor::import_goal(&mut conn, path, user_id)?;
            Ok(format!("Imported profile: {profile}, goal: {goal}, {weigh_ins} weigh-ins, {incomplete_days} incomplete-day markers, {targets} historic weekday targets and {reference} reference expenditure days"))
        }
        [command, csv, database, user_id, zone] if command == "macrofactor-food-log"
            && csv.ends_with(".csv") && !user_id.is_empty() => {
            // Reject an invalid zone before creating the database or user.
            let _: chrono_tz::Tz = zone.parse()?;
            let mut conn = tracker_db::open(Path::new(database))?;
            conn.execute("INSERT OR IGNORE INTO users(id) VALUES (?1)", [user_id])?;
            let stats = tracker_import::macrofactor_food_log::import(&mut conn, Path::new(csv), user_id, zone)?;
            Ok(format!("Imported {} entries and {} foods ({} skipped)",
                stats.entries, stats.foods, stats.skipped))
        }
        _ => Err("usage: tracker-import macrofactor <export.xlsx> <database.sqlite> <user-id>\n       tracker-import macrofactor-food-log <export.csv> <database.sqlite> <user-id> <IANA-zone>".into()),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    println!("{}", run(&args)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_or_unknown_commands() {
        assert!(run(&[]).is_err());
        assert!(
            run(&[
                "unknown".into(),
                "file.xlsx".into(),
                "db".into(),
                "user".into()
            ])
            .is_err()
        );
    }
}
