use super::*;
use crate::restore::{MAX_BACKUP, preview, restore};
use std::collections::HashMap;

#[path = "program_history_tests.rs"]
mod program_history_tests;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

fn source() -> Connection {
    let conn = tracker_db::open_in_memory().unwrap();
    conn.execute_batch("INSERT INTO users(id) VALUES ('alice');
        INSERT INTO foods(id,user_id,source,name) VALUES ('food','alice','custom','Soup');
        INSERT INTO foods(id,source,source_id,name) VALUES ('reference','cnf','42','Banana');
        INSERT INTO portions(id,food_id,name,grams) VALUES ('portion','reference','1 banana',118);
        INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('reference','energy',89);
        INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('recipe','alice','food',118,1);
        INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position,source_text) VALUES ('ingredient','recipe','reference',118,0,'1 banana');
        INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','alice','reference','portion',1,118,'2026-01-01T12:00:00Z','2026-01-01','UTC');
        INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',105);
        INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg) VALUES ('weight','alice','2026-01-01T12:00:00Z','2026-01-01','UTC',70);
        INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd) VALUES ('goal','alice',0,1.5,0.8,'2026-01-01',2400,480);
        INSERT INTO targets(id,user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g) VALUES ('target','alice','goal','2026-01-05',2400,100,60,350,30);
        INSERT INTO profiles(user_id,formula_sex,birth_date,height_cm,activity_factor) VALUES ('alice','male','1990-01-01',180,1.2);").unwrap();
    conn
}
fn destination() -> Connection {
    let conn = tracker_db::open_in_memory().unwrap();
    conn.execute_batch("INSERT INTO users(id) VALUES ('bob'),('mallory');
        INSERT INTO auth_accounts(user_id,username,password_hash,is_admin,must_change_password) VALUES ('bob','bob','untouched',0,0);").unwrap();
    conn
}
fn categories(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}

#[test]
fn cross_account_import_copies_dependencies_and_is_repeatable_without_credentials() {
    let source = source();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    let selected = categories(&["diary", "library", "weights", "programs"]);
    let personal = prepare(&conn, "bob", &backup, &selected).unwrap();
    let report = restore(&mut conn, "bob", &personal, &Resolutions::default()).unwrap();
    assert!(report.changed() > 0);
    assert!(
        personal["tables"]["profiles"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let diary = tracker_db::diary::entries_for_day(&conn, "bob", "2026-01-01").unwrap();
    assert_eq!(diary.len(), 1);
    assert_eq!(diary[0].food_name, "Banana");
    assert_eq!(diary[0].nutrients[0].amount, 105.0);
    assert_ne!(diary[0].id, "entry");
    assert_eq!(
        conn.query_row("SELECT count(*) FROM foods WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
    let recipes = tracker_db::recipes::list(&conn, "bob").unwrap();
    assert_eq!(recipes.len(), 1);
    assert_eq!(
        conn.query_row(
            "SELECT password_hash FROM auth_accounts WHERE user_id='bob'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "untouched"
    );
    let repeat = prepare(&conn, "bob", &backup, &selected).unwrap();
    assert_eq!(
        restore(&mut conn, "bob", &repeat, &Resolutions::default())
            .unwrap()
            .changed(),
        0
    );
    assert_eq!(
        tracker_db::diary::entries_for_day(&conn, "bob", "2026-01-01")
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn same_week_targets_for_different_programs_survive_personal_import_and_reimport() {
    let source = source();
    source.execute_batch("UPDATE goals SET ended_on='2026-01-06' WHERE id='goal';
        INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd)
        VALUES ('restart','alice',0,1.5,0.8,'2026-01-07',2600,480);
        INSERT INTO targets(id,user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g)
        VALUES ('restart-target','alice','restart','2026-01-05',2600,100,60,400,35);").unwrap();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    let selected = categories(&["programs"]);
    let prepared = prepare(&conn, "bob", &backup, &selected).unwrap();
    restore(&mut conn, "bob", &prepared, &Resolutions::default()).unwrap();
    let count: i64 = conn
        .query_row(
            "SELECT count(*) FROM targets WHERE user_id='bob' AND week_start='2026-01-05'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 2);
    for (source_id, calories) in [("goal", 2400.0), ("restart", 2600.0)] {
        let goal = copy_id("bob", "alice", "goals", source_id);
        assert_eq!(
            tracker_db::goals::for_program_week(&conn, "bob", &goal, "2026-01-05")
                .unwrap()
                .unwrap()
                .calories,
            calories
        );
    }
    let repeat = prepare(&conn, "bob", &backup, &selected).unwrap();
    assert_eq!(
        restore(&mut conn, "bob", &repeat, &Resolutions::default())
            .unwrap()
            .changed(),
        0
    );
}

#[test]
fn category_selection_never_imports_other_categories_and_diary_dependencies_are_hidden() {
    let source = source();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    for category in CATEGORIES {
        let mut conn = destination();
        let prepared = prepare(&conn, "bob", &backup, &categories(&[category])).unwrap();
        restore(&mut conn, "bob", &prepared, &Resolutions::default()).unwrap();
        assert_eq!(
            tracker_db::weigh_ins::list(&conn, "bob").unwrap().len(),
            usize::from(*category == "weights")
        );
        assert_eq!(
            tracker_db::diary::entries_for_day(&conn, "bob", "2026-01-01")
                .unwrap()
                .len(),
            usize::from(*category == "diary")
        );
        assert_eq!(
            tracker_db::goals::current(&conn, "bob").unwrap().is_some(),
            *category == "programs"
        );
        assert_eq!(
            tracker_db::profile::get(&conn, "bob").unwrap().is_some(),
            *category == "profile"
        );
        if *category == "diary" {
            assert_eq!(
                conn.query_row("SELECT library_hidden FROM foods", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                1
            );
        }
    }
}

#[test]
fn differing_duplicates_require_review_and_can_be_kept_or_replaced_atomically() {
    let source = source();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    let personal = prepare(&conn, "bob", &backup, &categories(&["weights"])).unwrap();
    restore(&mut conn, "bob", &personal, &Resolutions::default()).unwrap();
    conn.execute("UPDATE weigh_ins SET kg=80 WHERE user_id='bob'", [])
        .unwrap();
    assert_eq!(
        preview(&mut conn, "bob", &personal).unwrap().conflict_total,
        1
    );
    assert!(restore(&mut conn, "bob", &personal, &Resolutions::default()).is_err());
    assert_eq!(
        tracker_db::weigh_ins::list(&conn, "bob").unwrap()[0].kg,
        80.0
    );
    for (choice, expected) in [(Choice::Keep, 80.0), (Choice::Replace, 70.0)] {
        restore(
            &mut conn,
            "bob",
            &personal,
            &Resolutions {
                default: Some(choice),
                choices: HashMap::new(),
            },
        )
        .unwrap();
        assert_eq!(
            tracker_db::weigh_ins::list(&conn, "bob").unwrap()[0].kg,
            expected
        );
    }
}

#[test]
fn foreign_dependencies_invalid_categories_and_mixed_ownership_are_rejected() {
    let source = source();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let conn = destination();
    assert!(prepare(&conn, "bob", &backup, &[]).is_err());
    assert!(prepare(&conn, "bob", &backup, &categories(&["credentials"])).is_err());
    let mut broken = backup.clone();
    broken["tables"]["log_entries"][0]["food_id"] = "guessed-private-id".into();
    assert!(prepare(&conn, "bob", &broken, &categories(&["diary"])).is_err());
    broken = backup;
    broken["tables"]["weigh_ins"][0]["user_id"] = "mallory".into();
    assert!(prepare(&conn, "bob", &broken, &categories(&["weights"])).is_err());
}

#[test]
fn files_tagged_before_the_macro_tracker_rename_still_import() {
    let backup = crate::personal_export::backup(&source(), "alice").unwrap();
    let conn = destination();
    let selected = categories(&["weights"]);
    for tag in [
        "macro-tracker-personal-data-v1",
        "macro-tracker-user-backup-v1",
        "fitness-tracker-personal-data-v1",
        "fitness-tracker-user-backup-v1",
    ] {
        let mut file = backup.clone();
        file["format"] = tag.into();
        assert!(prepare(&conn, "bob", &file, &selected).is_ok(), "{tag}");
    }
    let mut unknown = backup;
    unknown["format"] = "other-tracker-personal-data-v1".into();
    assert!(prepare(&conn, "bob", &unknown, &selected).is_err());
}

#[test]
fn cyclic_recipes_are_rejected_and_program_duplicates_are_reviewed() {
    let source = source();
    source
        .execute("UPDATE recipe_ingredients SET food_id='food'", [])
        .unwrap();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    assert!(prepare(&conn, "bob", &backup, &categories(&["library"])).is_err());
    conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on) VALUES ('local-goal','bob',-0.2,1.5,0.8,'2026-01-01')", []).unwrap();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["programs"])).unwrap();
    assert!(preview(&mut conn, "bob", &prepared).unwrap().conflict_total > 0);
    assert!(restore(&mut conn, "bob", &prepared, &Resolutions::default()).is_err());
}

#[test]
fn obsolete_snapshot_values_are_reviewed_then_removed_only_with_explicit_replace() {
    let source = source();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["diary"])).unwrap();
    transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).unwrap();
    let entry_id: String = conn
        .query_row("SELECT id FROM log_entries WHERE user_id='bob'", [], |r| {
            r.get(0)
        })
        .unwrap();
    conn.execute(
        "INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES (?1,'protein',10)",
        [&entry_id],
    )
    .unwrap();
    let report = transfer(&mut conn, "bob", &prepared, &Resolutions::default(), false).unwrap();
    assert_eq!(report.conflict_total, 1);
    assert!(report.conflicts[0].id.starts_with("remove:log_nutrients:"));
    assert!(transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).is_err());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM log_nutrients", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
    transfer(
        &mut conn,
        "bob",
        &prepared,
        &Resolutions {
            default: Some(Choice::Replace),
            choices: HashMap::new(),
        },
        true,
    )
    .unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM log_nutrients", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

fn legacy_source() -> (Connection, String, String) {
    let mut conn = source();
    conn.execute_batch("DELETE FROM targets; DELETE FROM goals;")
        .unwrap();
    let archived = tracker_db::goals::start_program(
        &mut conn,
        &tracker_db::goals::ProgramInput::configuration("alice", Some(-0.1), None, 1.5, 0.8),
    )
    .unwrap();
    tracker_db::goals::check_in(
        &conn,
        &tracker_db::goals::CheckInInput::boundary("alice", "2026-01-05", 2400.0, 70.0),
    )
    .unwrap();
    let active = tracker_db::goals::start_program(
        &mut conn,
        &tracker_db::goals::ProgramInput::configuration("alice", None, Some(-0.25), 1.4, 0.8),
    )
    .unwrap();
    tracker_db::goals::check_in(
        &conn,
        &tracker_db::goals::CheckInInput::boundary("alice", "2026-01-12", 2400.0, 70.0),
    )
    .unwrap();
    (conn, archived, active)
}

#[test]
fn legacy_goal_versions_and_saved_targets_survive_preview_import_and_reimport() {
    let (source, archived, active) = legacy_source();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["programs"])).unwrap();
    assert_eq!(
        transfer(&mut conn, "bob", &prepared, &Resolutions::default(), false)
            .unwrap()
            .unresolved,
        0
    );
    transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).unwrap();
    let archived_copy = copy_id("bob", "alice", "goals", &archived);
    let active_copy = copy_id("bob", "alice", "goals", &active);
    assert_eq!(
        conn.query_row(
            "SELECT superseded FROM goals WHERE id=?1",
            [&archived_copy],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        tracker_db::goals::current(&conn, "bob")
            .unwrap()
            .unwrap()
            .id,
        active_copy
    );
    for (week, goal) in [("2026-01-05", &archived_copy), ("2026-01-12", &active_copy)] {
        assert_eq!(
            conn.query_row(
                "SELECT goal_id FROM targets WHERE user_id='bob' AND week_start=?1",
                [week],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            *goal
        );
        assert_eq!(
            tracker_db::goals::for_week(&conn, "bob", week).unwrap(),
            tracker_db::goals::for_week(&source, "alice", week).unwrap()
        );
    }
    assert_eq!(
        transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true)
            .unwrap()
            .changed(),
        0
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
    assert!(
        source
            .query_row("SELECT ended_on FROM goals WHERE id=?1", [archived], |r| {
                r.get::<_, Option<String>>(0)
            })
            .unwrap()
            .is_none()
    );
}

#[test]
fn legacy_goals_with_formula_priors_cached_by_reports_remain_portable() {
    let mut source = source();
    source
        .execute_batch("DELETE FROM targets; DELETE FROM goals;")
        .unwrap();
    let archived = tracker_db::goals::start_program(
        &mut source,
        &tracker_db::goals::ProgramInput::configuration("alice", Some(-0.1), None, 1.5, 0.8),
    )
    .unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2026, 1, 12).unwrap();
    crate::reporting::expenditure_history_at(&source, "alice", end, "2026-01-13").unwrap();
    tracker_db::goals::check_in(
        &source,
        &tracker_db::goals::CheckInInput::boundary("alice", "2026-01-05", 2400.0, 70.0),
    )
    .unwrap();
    let active = tracker_db::goals::start_program(
        &mut source,
        &tracker_db::goals::ProgramInput::configuration("alice", None, Some(-0.25), 1.4, 0.8),
    )
    .unwrap();
    crate::reporting::expenditure_history_at(&source, "alice", end, "2026-01-13").unwrap();
    assert_eq!(
        source
            .query_row(
                "SELECT count(*) FROM goals WHERE prior_mean IS NOT NULL AND prior_sd IS NOT NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        2
    );
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["programs"])).unwrap();
    transfer(&mut conn, "bob", &prepared, &Resolutions::default(), false).unwrap();
    transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).unwrap();
    for original in [archived, active] {
        let copied = copy_id("bob", "alice", "goals", &original);
        let values = |db: &Connection, id: &str| {
            db.query_row(
                "SELECT prior_mean,prior_sd,ended_on FROM goals WHERE id=?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, f64>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .unwrap()
        };
        assert_eq!(values(&conn, &copied), values(&source, &original));
    }
    assert_eq!(
        tracker_db::goals::for_week(&conn, "bob", "2026-01-05").unwrap(),
        tracker_db::goals::for_week(&source, "alice", "2026-01-05").unwrap()
    );
    assert_eq!(
        transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true)
            .unwrap()
            .changed(),
        0
    );
}

#[test]
fn migrated_undated_versions_keep_their_original_boundaries_and_references() {
    let (source, archived, _) = legacy_source();
    // Retained configuration versions have no dated interval, but their
    // identities and saved-target references must remain distinct.
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["programs"])).unwrap();
    transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).unwrap();
    assert_eq!(
        transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true)
            .unwrap()
            .changed(),
        0
    );
    let archived = copy_id("bob", "alice", "goals", &archived);
    assert_eq!(
        conn.query_row(
            "SELECT superseded FROM goals WHERE id=?1",
            [archived],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
}

#[test]
fn replacing_the_live_legacy_configuration_requires_review_and_keeps_archives_separate() {
    let (source, _, _) = legacy_source();
    source
        .execute("UPDATE goals SET prior_mean=2400,prior_sd=480", [])
        .unwrap();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    conn.execute(
        "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
        VALUES ('bob-first','bob','2026-01-01T12:00:00Z','2026-01-01','UTC',80)",
        [],
    )
    .unwrap();
    let existing = tracker_db::goals::start_program(
        &mut conn,
        &tracker_db::goals::ProgramInput::configuration("bob", Some(0.0), None, 1.8, 0.9),
    )
    .unwrap();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["programs"])).unwrap();
    let report = transfer(&mut conn, "bob", &prepared, &Resolutions::default(), false).unwrap();
    assert_eq!(report.conflict_total, 1);
    assert!(transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).is_err());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        1
    );
    transfer(
        &mut conn,
        "bob",
        &prepared,
        &Resolutions {
            default: Some(Choice::Keep),
            choices: HashMap::new(),
        },
        true,
    )
    .unwrap();
    let kept = tracker_db::goals::current(&conn, "bob").unwrap().unwrap();
    assert_eq!(kept.id, existing);
    assert_eq!(kept.protein_g_kg, 1.8);
    assert_eq!(
        conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
    transfer(
        &mut conn,
        "bob",
        &prepared,
        &Resolutions {
            default: Some(Choice::Replace),
            choices: HashMap::new(),
        },
        true,
    )
    .unwrap();
    assert_eq!(
        tracker_db::goals::current(&conn, "bob")
            .unwrap()
            .unwrap()
            .id,
        existing
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
    assert_eq!(
        transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true)
            .unwrap()
            .changed(),
        0
    );
}

#[test]
fn real_backwards_programs_and_unknown_legacy_markers_still_fail_atomically() {
    for (start, end, legacy) in [
        ("2026-01-01", "2025-12-31", false),
        ("2026-01-01", "0000-12-31", false),
        ("0001-01-01", "0000-01-01", true),
    ] {
        let source = source();
        let mut backup = crate::personal_export::backup(&source, "alice").unwrap();
        backup["tables"]["goals"][0]["started_on"] = start.into();
        backup["tables"]["goals"][0]["ended_on"] = end.into();
        if legacy {
            backup["tables"]["goals"][0]["prior_mean"] = Value::Null;
            backup["tables"]["goals"][0]["prior_sd"] = Value::Null;
        }
        let mut conn = destination();
        let prepared =
            prepare(&conn, "bob", &backup, &categories(&["programs", "weights"])).unwrap();
        assert!(
            transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true)
                .err()
                .unwrap()
                .contains("ends before")
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM goals", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM weigh_ins", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn incompatible_program_timelines_are_rejected_atomically_instead_of_resegmented() {
    let source = source();
    let backup = crate::personal_export::backup(&source, "alice").unwrap();
    let mut conn = destination();
    conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on) VALUES ('future','bob',0,1.5,0.8,'2027-01-01')", []).unwrap();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["programs", "weights"])).unwrap();
    assert!(
        transfer(&mut conn, "bob", &prepared, &Resolutions::default(), false)
            .err()
            .unwrap()
            .contains("overlap")
    );
    assert!(transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).is_err());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM weigh_ins WHERE user_id='bob'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    let mut compatible = backup;
    compatible["tables"]["goals"][0]["ended_on"] = "2026-12-31".into();
    let prepared = prepare(
        &conn,
        "bob",
        &compatible,
        &categories(&["programs", "weights"]),
    )
    .unwrap();
    transfer(&mut conn, "bob", &prepared, &Resolutions::default(), true).unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
}

#[test]
fn absent_recipe_children_are_reviewed_after_natural_parent_id_remapping() {
    let source = source();
    let mut backup = crate::personal_export::backup(&source, "alice").unwrap();
    backup["user_id"] = "bob".into();
    for table in backup["tables"].as_object_mut().unwrap().values_mut() {
        for row in table.as_array_mut().unwrap() {
            if row["user_id"] == "alice" {
                row["user_id"] = "bob".into();
            }
        }
    }
    backup["tables"]["foods"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["id"] == "food")
        .unwrap()["source_id"] = "canonical".into();
    let mut conn = destination();
    conn.execute_batch("INSERT INTO foods(id,user_id,source,source_id,name) VALUES ('local-food','bob','custom','canonical','Soup');
        INSERT INTO foods(id,source,name) VALUES ('local-ref','cnf','Banana');
        INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('local-recipe','bob','local-food',118,1);
        INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES ('local-first','local-recipe','local-ref',118,0),('local-obsolete','local-recipe','local-ref',20,1);").unwrap();
    let prepared = prepare(&conn, "bob", &backup, &categories(&["library"])).unwrap();
    let report = transfer(&mut conn, "bob", &prepared, &Resolutions::default(), false).unwrap();
    assert!(
        report
            .conflicts
            .iter()
            .any(|c| c.id.starts_with("remove:recipe_ingredients:"))
    );
    transfer(
        &mut conn,
        "bob",
        &prepared,
        &Resolutions {
            default: Some(Choice::Replace),
            choices: HashMap::new(),
        },
        true,
    )
    .unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM recipe_ingredients WHERE recipe_id='local-recipe'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}

#[tokio::test]
async fn legacy_personal_export_round_trips_programs_through_the_web_import_endpoints() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let mut db = tracker_db::open(&database).unwrap();
    db.execute("INSERT INTO users(id) VALUES ('alice'),('bob')", [])
        .unwrap();
    let (source, _, _) = legacy_source();
    let original = crate::personal_export::backup(&source, "alice").unwrap();
    restore(&mut db, "alice", &original, &Resolutions::default()).unwrap();
    let app = |owner: &str| {
        crate::request_context::fixture_app(crate::Owner {
            database: database.clone().into(),
            user_id: owner.to_owned().into(),
        })
    };
    let response = app("alice")
        .oneshot(
            Request::builder()
                .uri("/api/v1/data/personal/export")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let backup: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), MAX_BACKUP).await.unwrap()).unwrap();
    for endpoint in ["preview", "import", "import"] {
        let body = serde_json::json!({"backup": backup, "categories": ["programs"], "confirmation":"IMPORT"});
        let response = app("bob")
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/data/personal/{endpoint}"))
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    assert_eq!(
        db.query_row("SELECT count(*) FROM goals WHERE user_id='bob'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
    for week in ["2026-01-05", "2026-01-12"] {
        assert_eq!(
            tracker_db::goals::for_week(&db, "bob", week).unwrap(),
            tracker_db::goals::for_week(&source, "alice", week).unwrap()
        );
    }
}

#[tokio::test]
async fn personal_export_is_importable_and_api_uses_its_owner_not_the_file_owner() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let mut db = tracker_db::open(&database).unwrap();
    db.execute("INSERT INTO users(id) VALUES ('alice'),('bob')", [])
        .unwrap();
    let original = crate::personal_export::backup(&source(), "alice").unwrap();
    restore(&mut db, "alice", &original, &Resolutions::default()).unwrap();
    let app = |owner: &str| {
        crate::request_context::fixture_app(crate::Owner {
            database: database.clone().into(),
            user_id: owner.to_owned().into(),
        })
    };
    let response = app("alice")
        .oneshot(
            Request::builder()
                .uri("/api/v1/data/personal/export")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let backup: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), MAX_BACKUP).await.unwrap()).unwrap();
    assert_eq!(backup["format"], PORTABLE_FORMAT);
    for endpoint in ["preview", "import"] {
        let body = serde_json::json!({"backup": backup, "categories": ["diary", "library"], "confirmation":"IMPORT"});
        let response = app("bob")
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/data/personal/{endpoint}"))
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    assert_eq!(
        tracker_db::diary::entries_for_day(&db, "bob", "2026-01-01")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        tracker_db::diary::entries_for_day(&db, "alice", "2026-01-01")
            .unwrap()
            .len(),
        1
    );
}
