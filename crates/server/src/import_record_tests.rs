//! Temporary equivalence gate before deleting the reviewed CSV adapter.
use super::PreviewRow;
use std::collections::BTreeMap;

fn snapshot(conn: &tracker_db::rusqlite::Connection) -> serde_json::Value {
    let entries:Vec<_>=conn.prepare("SELECT f.name,e.quantity,e.grams,e.eaten_at,e.local_date,e.time_zone,e.import_key,p.name,p.grams FROM log_entries e JOIN foods f ON f.id=e.food_id JOIN portions p ON p.id=e.portion_id ORDER BY e.import_key").unwrap().query_map([],|row| {
        let nutrients:Vec<(String,f64)>=conn.prepare("SELECT nutrient_key,amount FROM log_nutrients WHERE entry_id=(SELECT id FROM log_entries WHERE import_key=?1) ORDER BY nutrient_key").unwrap().query_map([row.get::<_,String>(6)?],|r|Ok((r.get(0)?,r.get(1)?))).unwrap().map(Result::unwrap).collect();
        Ok(serde_json::json!({"name":row.get::<_,String>(0)?,"quantity":row.get::<_,f64>(1)?,"grams":row.get::<_,f64>(2)?,"eaten_at":row.get::<_,String>(3)?,"date":row.get::<_,String>(4)?,"zone":row.get::<_,String>(5)?,"key":row.get::<_,String>(6)?,"portion":row.get::<_,String>(7)?,"portion_grams":row.get::<_,f64>(8)?,"nutrients":nutrients}))
    }).unwrap().map(Result::unwrap).collect();
    let profiles:Vec<(String,String,f64)>=conn.prepare("SELECT f.name,n.nutrient_key,n.amount_per_100g FROM foods f JOIN food_nutrients n ON n.food_id=f.id ORDER BY f.name,n.nutrient_key").unwrap().query_map([],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))).unwrap().map(Result::unwrap).collect();
    serde_json::json!({"entries":entries,"profiles":profiles})
}

#[test]
fn direct_review_save_matches_csv_roundtrip_snapshots_and_identity() {
    let row = |name: &str, quantity, grams, nutrients| PreviewRow {
        date: "2026-11-01".into(),
        time: "01:30".into(),
        name: name.into(),
        serving: " serving ".into(),
        quantity,
        grams_per_serving: grams,
        nutrients,
    };
    let rows = vec![
        row(
            " Food ",
            2.0,
            25.0,
            BTreeMap::from([
                ("Calories (kcal)".into(), 600.0),
                ("Protein (g)".into(), 0.0),
                ("Unknown (mg)".into(), 2.0),
                ("Serving Weight (g)".into(), 25.0),
            ]),
        ),
        row(
            "Food",
            1.0,
            100.0,
            BTreeMap::from([("Calories (kcal)".into(), 200.0)]),
        ),
        row("Overflow", 1e308, 1e308, BTreeMap::new()),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("macrofactor-upload.csv");
    std::fs::write(&path, legacy_csv_from_preview(&rows).unwrap()).unwrap();
    let mut legacy = tracker_db::test_support::memory(&["user"]);
    let mut direct = tracker_db::test_support::memory(&["user"]);
    let before =
        tracker_import::macrofactor_food_log::import(&mut legacy, &path, "user", "America/Toronto")
            .unwrap();
    let after = tracker_import::macrofactor_food_log::save_reviewed(
        &mut direct,
        "user",
        "macrofactor-upload.csv",
        "America/Toronto",
        &rows,
    )
    .unwrap();
    assert_eq!(before, after);
    assert_eq!(snapshot(&legacy), snapshot(&direct));
    assert_eq!(after.entries, 2);
    assert_eq!(after.skipped, 1);
    assert_eq!(
        tracker_import::macrofactor_food_log::save_reviewed(
            &mut direct,
            "user",
            "macrofactor-upload.csv",
            "America/Toronto",
            &rows
        )
        .unwrap()
        .entries,
        0
    );
}

// Frozen test-only reference after the production round-trip was deleted.
fn legacy_csv_from_preview(rows: &[PreviewRow]) -> Result<Vec<u8>, String> {
    // Preserve the MacroFactor headers so the existing importer handles nutrient
    // snapshots and portion matching. Unknown nutrient headers are ignored there.
    let mut headers = vec![
        "Date".to_owned(),
        "Time".into(),
        "Food Name".into(),
        "Serving Size".into(),
        "Serving Qty".into(),
        "Serving Weight (g)".into(),
    ];
    for row in rows {
        for key in row.nutrients.keys() {
            if !headers.contains(key) {
                headers.push(key.clone());
            }
        }
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(&headers).map_err(|e| e.to_string())?;
    for row in rows {
        let record: Vec<_> = headers
            .iter()
            .map(|h| match h.as_str() {
                "Date" => row.date.clone(),
                "Time" => row.time.clone(),
                "Food Name" => row.name.clone(),
                "Serving Size" => row.serving.clone(),
                "Serving Qty" => row.quantity.to_string(),
                "Serving Weight (g)" => row.grams_per_serving.to_string(),
                _ => row
                    .nutrients
                    .get(h)
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            })
            .collect();
        writer.write_record(record).map_err(|e| e.to_string())?;
    }
    writer.into_inner().map_err(|e| e.to_string())
}
