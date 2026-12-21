//! Command-line entry point for local data imports.

use std::{
    error::Error,
    path::{Path, PathBuf},
};

use tracker_import::catalogue::{Locations, Outcome, Source};

const USAGE: &str =
    "usage: tracker-import catalogue [<data-dir>] <database.sqlite> [--allow-existing]
           [--cnf DIR] [--fdc-foundation DIR] [--fdc-sr-legacy DIR]
           [--fdc-fndds DIR] [--fdc-branded DIR] [--off FILE]
       tracker-import macrofactor <export.xlsx> <database.sqlite> <user-id>
       tracker-import macrofactor-food-log <export.csv> <database.sqlite> <user-id> <IANA-zone>";

fn run(args: &[String]) -> Result<String, Box<dyn Error>> {
    match args {
        [command, rest @ ..] if command == "catalogue" => import_catalogue(&parse_catalogue(rest)?),
        [command, workbook, database, user_id]
            if command == "macrofactor" && workbook.ends_with(".xlsx") && !user_id.is_empty() =>
        {
            let mut conn = tracker_db::open(Path::new(database))?;
            conn.execute("INSERT OR IGNORE INTO users(id) VALUES (?1)", [user_id])?;
            let path = Path::new(workbook);
            let mut opened = calamine::open_workbook_auto(path)?;
            let mut weigh_ins = 0;
            let stats = tracker_import::macrofactor::import_workbook(
                &mut conn,
                Some(&mut opened),
                user_id,
                |conn, workbook| {
                    weigh_ins = tracker_import::macrofactor::import_scale_weights(
                        conn,
                        workbook.unwrap(),
                        user_id,
                    )?;
                    Ok(())
                },
                |_| Ok(()),
            )?;
            let tracker_import::macrofactor::WorkbookStats {
                profile,
                goal,
                incomplete_days,
                targets,
                reference,
            } = stats;
            Ok(format!(
                "Imported profile: {profile}, goal: {goal}, {weigh_ins} weigh-ins, {incomplete_days} incomplete-day markers, {targets} historic weekday targets and {reference} reference expenditure days"
            ))
        }
        [command, csv, database, user_id, zone]
            if command == "macrofactor-food-log"
                && csv.ends_with(".csv")
                && !user_id.is_empty() =>
        {
            // Reject an invalid zone before creating the database or user.
            let _: chrono_tz::Tz = zone.parse()?;
            let mut conn = tracker_db::open(Path::new(database))?;
            conn.execute("INSERT OR IGNORE INTO users(id) VALUES (?1)", [user_id])?;
            let stats = tracker_import::macrofactor_food_log::import(
                &mut conn,
                Path::new(csv),
                user_id,
                zone,
            )?;
            Ok(format!(
                "Imported {} entries and {} foods ({} skipped)",
                stats.entries, stats.foods, stats.skipped
            ))
        }
        _ => Err(USAGE.into()),
    }
}

/// The `catalogue` command's arguments.
#[derive(Debug, PartialEq)]
struct CatalogueArgs {
    locations: Locations,
    database: PathBuf,
    allow_existing: bool,
}

/// `[<data-dir>] <database> [--allow-existing] [--<source> PATH]…`, with
/// options anywhere and as `--cnf PATH` or `--cnf=PATH`.
fn parse_catalogue(args: &[String]) -> Result<CatalogueArgs, String> {
    let mut positional = Vec::new();
    let mut locations = Locations::default();
    let mut allow_existing = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--allow-existing" {
            allow_existing = true;
        } else if let Some(option) = arg.strip_prefix("--") {
            let (flag, inline) = match option.split_once('=') {
                Some((name, path)) => (format!("--{name}"), Some(path.to_owned())),
                None => (arg.clone(), None),
            };
            let source =
                Source::from_flag(&flag).ok_or(format!("unknown option {flag}\n{USAGE}"))?;
            let path = inline
                .or_else(|| args.next().cloned())
                .ok_or(format!("{flag} needs a path"))?;
            if locations.given.iter().any(|(given, _)| *given == source) {
                return Err(format!("{flag} given more than once"));
            }
            locations.given.push((source, path.into()));
        } else {
            positional.push(PathBuf::from(arg));
        }
    }
    let database = match positional.len() {
        1 | 2 => positional.pop(),
        _ => None,
    }
    .ok_or(USAGE)?;
    locations.data = positional.pop();
    if locations.data.is_none() && locations.given.is_empty() {
        return Err(format!(
            "nothing to import: give a data directory or a source path\n{USAGE}"
        ));
    }
    Ok(CatalogueArgs {
        locations,
        database,
        allow_existing,
    })
}

fn import_catalogue(args: &CatalogueArgs) -> Result<String, Box<dyn Error>> {
    let database = args.database.as_path();
    // Refuse owned databases before `open` can migrate or reseed them.
    // Keep the importer's check too, in case another writer added an owner.
    if database.exists() && !args.allow_existing {
        let conn = tracker_db::open_existing(database)?;
        tracker_import::catalogue::ensure_catalogue_only(&conn, false)
            .map_err(|error| -> Box<dyn Error> { error })?;
    }
    let mut conn = tracker_db::open(database)?;
    let results =
        tracker_import::catalogue::import(&mut conn, &args.locations, args.allow_existing)
            .map_err(|error| -> Box<dyn Error> { error })?;
    Ok(catalogue_report(&results))
}

fn catalogue_report(results: &[(Source, Outcome)]) -> String {
    let mut lines: Vec<_> = results
        .iter()
        .map(|(source, outcome)| {
            let name = source.name();
            match outcome {
                Outcome::Imported(stats) => {
                    format!("{name}: {} added, {} skipped", stats.added, stats.skipped)
                }
                Outcome::Missing(path) => {
                    format!("{name}: not downloaded ({} not found)", path.display())
                }
                Outcome::NotGiven => format!("{name}: skipped (no path given)"),
            }
        })
        .collect();
    if !results
        .iter()
        .any(|(_, outcome)| matches!(outcome, Outcome::Imported(_)))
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
        let args = CatalogueArgs {
            locations: Locations {
                data: Some("missing-inputs".into()),
                given: Vec::new(),
            },
            database: database.clone(),
            allow_existing: false,
        };
        assert!(
            import_catalogue(&args)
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
            (Source::Cnf, Outcome::Imported(stats)),
            (
                Source::Off,
                Outcome::Missing("data/off/products.csv.gz".into()),
            ),
        ]);
        assert_eq!(
            report,
            "cnf: 3 added, 1 skipped\noff: not downloaded (data/off/products.csv.gz not found)"
        );
        let report = catalogue_report(&[
            (Source::Cnf, Outcome::Missing("data/cnf".into())),
            (Source::Off, Outcome::NotGiven),
        ]);
        assert!(report.contains("off: skipped (no path given)"), "{report}");
        assert!(report.ends_with("cached barcode lookups."), "{report}");
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn parses_a_data_directory_with_source_paths_anywhere() {
        let args = parse_catalogue(&strings(&[
            "--off",
            "/big/off.csv.gz",
            "data",
            "--allow-existing",
            "tracker.sqlite",
            "--cnf=/downloads/cnf 2026",
        ]))
        .unwrap();
        assert_eq!(
            args,
            CatalogueArgs {
                locations: Locations {
                    data: Some("data".into()),
                    given: vec![
                        (Source::Off, "/big/off.csv.gz".into()),
                        (Source::Cnf, "/downloads/cnf 2026".into()),
                    ],
                },
                database: "tracker.sqlite".into(),
                allow_existing: true,
            }
        );
    }

    #[test]
    fn a_single_positional_argument_is_the_database() {
        let args =
            parse_catalogue(&strings(&["tracker.sqlite", "--fdc-branded", "branded"])).unwrap();
        assert_eq!(args.database, PathBuf::from("tracker.sqlite"));
        assert_eq!(args.locations.data, None);
        assert_eq!(
            args.locations.given,
            [(
                Source::from_flag("--fdc-branded").unwrap(),
                "branded".into()
            )]
        );
    }

    #[test]
    fn rejects_unusable_catalogue_arguments() {
        for (args, expected) in [
            (vec!["tracker.sqlite"], "nothing to import"),
            (vec![], "usage:"),
            (vec!["a", "b", "c"], "usage:"),
            (
                vec!["data", "tracker.sqlite", "--usda", "x"],
                "unknown option --usda",
            ),
            (
                vec!["data", "tracker.sqlite", "--off"],
                "--off needs a path",
            ),
            (
                vec!["tracker.sqlite", "--off", "a", "--off=b"],
                "--off given more than once",
            ),
        ] {
            let error = parse_catalogue(&strings(&args)).unwrap_err();
            assert!(error.starts_with(expected), "{args:?}: {error}");
        }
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
