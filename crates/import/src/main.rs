//! Command-line entry point for local data imports.

use std::{error::Error, path::Path};

use tracker_import::catalogue::Outcome;

fn run(args: &[String]) -> Result<String, Box<dyn Error>> {
    match args {
        [command, data, database] if command == "catalogue" => {
            import_catalogue(data, database, false)
        }
        [command, data, database, flag] if command == "catalogue" && flag == "--allow-existing" => {
            import_catalogue(data, database, true)
        }
        [command, workbook, database, user_id] if command == "macrofactor"
            && workbook.ends_with(".xlsx") && !user_id.is_empty() => {
            let mut conn = tracker_db::open(Path::new(database))?;
            conn.execute("INSERT OR IGNORE INTO users(id) VALUES (?1)", [user_id])?;
            let path = Path::new(workbook);
            let mut opened=calamine::open_workbook_auto(path)?;
            let mut weigh_ins = 0;
            let stats = tracker_import::macrofactor::import_workbook(&mut conn, Some(&mut opened), user_id,
                |conn, workbook| {
                    weigh_ins = tracker_import::macrofactor::import_scale_weights(conn, workbook.unwrap(), user_id)?;
                    Ok(())
                }, |_| Ok(()))?;
            let tracker_import::macrofactor::WorkbookStats { profile, goal, incomplete_days, targets, reference } = stats;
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
        _ => Err("usage: tracker-import catalogue <data-dir> <database.sqlite> [--allow-existing]\n       tracker-import macrofactor <export.xlsx> <database.sqlite> <user-id>\n       tracker-import macrofactor-food-log <export.csv> <database.sqlite> <user-id> <IANA-zone>".into()),
    }
}

fn import_catalogue(
    data: &str,
    database: &str,
    allow_existing: bool,
) -> Result<String, Box<dyn Error>> {
    let database = Path::new(database);
    // Refuse owned databases before `open` can migrate or reseed them.
    // Keep the importer's check too, in case another writer added an owner.
    if database.exists() && !allow_existing {
        let conn = tracker_db::open_existing(database)?;
        tracker_import::catalogue::ensure_catalogue_only(&conn, false)
            .map_err(|error| -> Box<dyn Error> { error })?;
    }
    let mut conn = tracker_db::open(database)?;
    let results = tracker_import::catalogue::import(&mut conn, Path::new(data), allow_existing)
        .map_err(|error| -> Box<dyn Error> { error })?;
    Ok(catalogue_report(&results))
}

fn catalogue_report(results: &[(&str, Outcome)]) -> String {
    let mut lines: Vec<_> = results
        .iter()
        .map(|(name, outcome)| match outcome {
            Outcome::Imported(stats) => {
                format!("{name}: {} added, {} skipped", stats.added, stats.skipped)
            }
            Outcome::Missing(path) => {
                format!("{name}: not downloaded ({} not found)", path.display())
            }
        })
        .collect();
    if results
        .iter()
        .all(|(_, outcome)| matches!(outcome, Outcome::Missing(_)))
    {
        lines.push("No catalogues found: search will only find custom foods, recipes and cached barcode lookups.".into());
    }
    lines.join("\n")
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
    fn catalogue_cli_refuses_existing_owner_without_deleting_database() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("owned.sqlite");
        {
            let conn = tracker_db::open(&database).unwrap();
            conn.execute("INSERT INTO users(id) VALUES ('owner')", [])
                .unwrap();
        }
        let args = vec![
            "catalogue".into(),
            "missing-inputs".into(),
            database.to_str().unwrap().into(),
        ];
        assert!(
            run(&args)
                .unwrap_err()
                .to_string()
                .contains("--allow-existing")
        );
        let conn = tracker_db::open_existing(&database).unwrap();
        assert!(tracker_db::has_personal_data(&conn).unwrap());
        let mut allowed = args;
        allowed.push("--allow-existing".into());
        assert!(
            !run(&allowed)
                .unwrap_err()
                .to_string()
                .contains("--allow-existing")
        );
        assert!(tracker_db::has_personal_data(&conn).unwrap());
    }

    #[test]
    fn catalogue_refusal_does_not_migrate_an_existing_personal_database() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("legacy.sqlite");
        let conn = tracker_db::rusqlite::Connection::open(&database).unwrap();
        conn.execute_batch(
            "CREATE TABLE users(id TEXT PRIMARY KEY); INSERT INTO users(id) VALUES ('owner');",
        )
        .unwrap();
        assert!(
            import_catalogue("missing-inputs", database.to_str().unwrap(), false)
                .unwrap_err()
                .to_string()
                .contains("--allow-existing")
        );
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 0);
        let tables: usize = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 1);
        assert!(tracker_db::has_personal_data(&conn).unwrap());
    }

    #[test]
    fn catalogue_report_lists_skipped_sources() {
        let stats = tracker_import::ImportStats {
            added: 3,
            skipped: 1,
        };
        let report = catalogue_report(&[
            ("cnf", Outcome::Imported(stats)),
            ("off", Outcome::Missing("data/off/products.csv.gz".into())),
        ]);
        assert_eq!(
            report,
            "cnf: 3 added, 1 skipped\noff: not downloaded (data/off/products.csv.gz not found)"
        );
        let report = catalogue_report(&[("cnf", Outcome::Missing("data/cnf".into()))]);
        assert!(report.ends_with("cached barcode lookups."), "{report}");
    }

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
