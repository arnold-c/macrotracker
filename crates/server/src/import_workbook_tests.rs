//! Shared-memory reader equivalence and existing category failure boundaries.
use super::parse_weights;
use tracker_import::macrofactor;

const WEIGHTS: &str = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Date</t></is></c><c r="B1" t="inlineStr"><is><t>Weight (kg)</t></is></c></row><row r="2"><c r="A2" t="d"><v>2026-01-01T00:00:00</v></c><c r="B2"><v>80</v></c></row></sheetData></worksheet>"#;
const PARTIAL: &str = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Date</t></is></c><c r="B1" t="inlineStr"><is><t>Partial</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>2026-01-01</t></is></c><c r="B2" t="inlineStr"><is><t>Yes</t></is></c></row></sheetData></worksheet>"#;

#[test]
fn memory_reader_matches_file_reader_and_is_reused_across_categories() {
    let bytes =
        crate::fixtures::workbook::xlsx(&[("Scale Weight", WEIGHTS), ("Partial Logging", PARTIAL)]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("export.xlsx");
    std::fs::write(&path, &bytes).unwrap();
    let mut file = calamine::open_workbook_auto(&path).unwrap();
    let mut memory = macrofactor::open_xlsx(&bytes).unwrap();
    let from_file = parse_weights(&mut file).unwrap();
    let from_memory = parse_weights(&mut memory).unwrap();
    assert_eq!(
        serde_json::to_value(from_file).unwrap(),
        serde_json::to_value(from_memory).unwrap()
    );
    let mut legacy = tracker_db::test_support::memory(&["user"]);
    let mut direct = tracker_db::test_support::memory(&["user"]);
    assert_eq!(
        macrofactor::import_scale_weights(&mut legacy, &mut file, "user").unwrap(),
        1
    );
    assert_eq!(
        macrofactor::import_scale_weights(&mut direct, &mut memory, "user").unwrap(),
        1
    );
    assert_eq!(
        macrofactor::import_partial_logging(&mut legacy, &mut file, "user").unwrap(),
        1
    );
    assert_eq!(
        macrofactor::import_partial_logging(&mut direct, &mut memory, "user").unwrap(),
        1
    );
    let weights = |conn: &tracker_db::rusqlite::Connection| -> Vec<(String, f64, String, String)> {
        conn.prepare("SELECT local_date,kg,measured_at,time_zone FROM weigh_ins WHERE user_id='user' ORDER BY local_date,measured_at").unwrap().query_map([],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?))).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(weights(&legacy), weights(&direct));
    assert_eq!(weights(&direct)[0].3, "UTC");
    assert_eq!(
        tracker_db::summary::for_day_at(&legacy, "user", "2026-01-01", "2026-01-02").unwrap(),
        tracker_db::summary::for_day_at(&direct, "user", "2026-01-01", "2026-01-02").unwrap()
    );
    assert_eq!(
        macrofactor::import_scale_weights(&mut direct, &mut memory, "user").unwrap(),
        0
    );
    assert!(
        tracker_import::macrofactor_library::parse(&mut memory)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn later_category_failure_does_not_undo_earlier_committed_categories() {
    let bad = PARTIAL.replace("Yes", "Unknown");
    let bytes =
        crate::fixtures::workbook::xlsx(&[("Scale Weight", WEIGHTS), ("Partial Logging", &bad)]);
    let mut memory = macrofactor::open_xlsx(&bytes).unwrap();
    let mut conn = tracker_db::test_support::memory(&["user"]);
    macrofactor::import_scale_weights(&mut conn, &mut memory, "user").unwrap();
    assert!(macrofactor::import_partial_logging(&mut conn, &mut memory, "user").is_err());
    assert_eq!(tracker_db::weigh_ins::list(&conn, "user").unwrap().len(), 1);
    let markers: usize = conn
        .query_row("SELECT count(*) FROM logged_days", [], |row| row.get(0))
        .unwrap();
    assert_eq!(markers, 0);
}

#[test]
fn workbook_orchestrator_commits_categories_before_failed_review_hook() {
    let empty = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Date</t></is></c></row></sheetData></worksheet>"#;
    let targets = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Program Update Date</t></is></c><c r="B1" t="inlineStr"><is><t>Program Weekday</t></is></c><c r="C1" t="inlineStr"><is><t>Calories (kcal)</t></is></c><c r="D1" t="inlineStr"><is><t>Fat (g)</t></is></c><c r="E1" t="inlineStr"><is><t>Protein (g)</t></is></c><c r="F1" t="inlineStr"><is><t>Carbs (g)</t></is></c><c r="G1" t="inlineStr"><is><t>Expenditure (kcal)</t></is></c></row></sheetData></worksheet>"#;
    let bytes = crate::fixtures::workbook::xlsx(&[
        ("Partial Logging", PARTIAL),
        ("Nutrition Program Settings", targets),
        ("Expenditure", empty),
    ]);
    let mut opened = macrofactor::open_xlsx(&bytes).unwrap();
    let mut conn = tracker_db::test_support::memory(&["user"]);
    // A pre-existing profile intentionally avoids requiring its workbook sheet.
    tracker_db::profile::save(
        &conn,
        "user",
        &tracker_db::profile::Profile {
            formula_sex: "male".into(),
            birth_date: "1990-01-01".into(),
            height_cm: 180.0,
            activity_factor: 1.2,
        },
    )
    .unwrap();
    let error = macrofactor::import_workbook(
        &mut conn,
        Some(&mut opened),
        "user",
        |_, _| Ok(()),
        |_| Err("review evidence failed".into()),
    )
    .err()
    .unwrap();
    assert_eq!(error.to_string(), "review evidence failed");
    let markers: usize = conn
        .query_row(
            "SELECT count(*) FROM logged_days WHERE user_id='user'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(markers, 1);
    assert!(tracker_db::goals::current(&conn, "user").unwrap().is_none());
}
