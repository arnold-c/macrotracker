use super::*;

fn reported_backup() -> Value {
    let source = source();
    let mut backup = crate::import::backup(&source,"alice").unwrap();
    backup["tables"]["weigh_ins"][0]["local_date"] = "2024-08-14".into();
    let original = backup["tables"]["goals"][0].clone();
    let mut goals = Vec::new();
    for (id,start,end,mean,sd) in [
        ("legacy","0001-01-01",Some("2026-09-28"),2100.0,420.0),
        ("zero-day","2026-09-29",Some("2026-09-28"),2200.0,100.0),
        ("ongoing","2026-09-29",None,2200.0,100.0)] {
        let mut goal = original.clone();
        goal.as_object_mut().unwrap().remove("superseded");
        goal["id"] = id.into();
        goal["started_on"] = start.into();
        goal["ended_on"] = end.into();
        goal["prior_mean"] = mean.into();
        goal["prior_sd"] = sd.into();
        goals.push(goal);
    }
    backup["tables"]["goals"] = goals.into();
    backup["tables"]["targets"][0]["goal_id"] = "zero-day".into();
    backup
}

#[test]
fn repaired_history_exports_and_round_trips_with_retained_version_targets() {
    let backup = reported_backup();
    // Recovery of an older JSON uses exactly the same repair as startup.
    let mut recovered = tracker_db::open_in_memory().unwrap();
    assert_eq!(restore_fresh(&mut recovered,&backup).unwrap(),"alice");
    let exported = crate::import::backup(&recovered,"alice").unwrap();
    let programs = tracker_db::programs::timeline(&recovered,"alice","2026-10-01").unwrap();
    assert_eq!(programs.len(),2);
    assert_eq!(programs[0].started_on,"2024-08-14");
    assert_eq!(programs[1].started_on,"2026-09-29");
    let version = exported["tables"]["goals"].as_array().unwrap().iter().find(|g| g["id"]=="zero-day").unwrap();
    assert!(version["started_on"].is_null() && version["ended_on"].is_null());
    assert_eq!(version["superseded"],1);
    assert_eq!(exported["tables"]["targets"][0]["goal_id"],"zero-day");
    assert_eq!(exported["tables"]["targets"][0]["calories"],backup["tables"]["targets"][0]["calories"]);
    for input in [&backup,&exported] {
        let mut conn = destination();
        let prepared = prepare(&conn,"bob",input,&categories(&["programs"])).unwrap();
        assert_eq!(transfer(&mut conn,"bob",&prepared,&Resolutions::default(),false).unwrap().unresolved,0);
        transfer(&mut conn,"bob",&prepared,&Resolutions::default(),true).unwrap();
        assert_eq!(transfer(&mut conn,"bob",&prepared,&Resolutions::default(),true).unwrap().changed(),0);
        assert_eq!(tracker_db::programs::timeline(&conn,"bob","2026-10-01").unwrap().len(),2);
        assert_eq!(conn.query_row("SELECT count(*) FROM goals WHERE user_id='bob'",[],|r|r.get::<_,i64>(0)).unwrap(),3);
        assert_eq!(conn.query_row("SELECT goal_id FROM targets WHERE user_id='bob'",[],|r|r.get::<_,String>(0)).unwrap(),copy_id("bob","alice","goals","zero-day"));
    }
}

fn boundary_change() -> (Connection, Value, Resolutions) {
    let conn = source();
    conn.execute_batch("UPDATE goals SET ended_on='2026-01-31';
        INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd)
        VALUES ('second','alice',0,1.5,0.8,'2026-02-01',2200,440);").unwrap();
    let mut backup = crate::import::backup(&conn,"alice").unwrap();
    for goal in backup["tables"]["goals"].as_array_mut().unwrap() {
        if goal["id"]=="goal" { goal["ended_on"] = "2026-02-14".into(); }
        else { goal["started_on"] = "2026-02-15".into(); }
    }
    let prepared = prepare(&conn,"alice",&backup,&categories(&["programs"])).unwrap();
    let choices = Resolutions { default:Some(Choice::Replace),choices:HashMap::new() };
    (conn,prepared,choices)
}

#[test]
fn reviewed_compatible_boundary_changes_are_applied_as_one_interval_batch() {
    let (mut conn,prepared,choices) = boundary_change();
    transfer(&mut conn,"alice",&prepared,&choices,true).unwrap();
    let programs = tracker_db::programs::timeline(&conn,"alice","2026-03-01").unwrap();
    assert_eq!(programs[0].ended_on.as_deref(),Some("2026-02-14"));
    assert_eq!(programs[1].started_on,"2026-02-15");
    assert_eq!(transfer(&mut conn,"alice",&prepared,&Resolutions::default(),true).unwrap().changed(),0);
}

#[test]
fn failure_after_staged_program_writes_rolls_back_dates_visibility_and_targets() {
    let (mut conn,mut prepared,choices) = boundary_change();
    let before = crate::import::backup(&conn,"alice").unwrap();
    prepared["tables"]["targets"][0]["calories"] = 2500.into();
    conn.execute_batch("CREATE TEMP TRIGGER fail_target_restore BEFORE UPDATE ON targets
        BEGIN SELECT RAISE(ABORT,'target restore failed'); END;").unwrap();
    assert!(transfer(&mut conn,"alice",&prepared,&choices,true).is_err());
    assert_eq!(crate::import::backup(&conn,"alice").unwrap(),before);
}

#[test]
fn repaired_intervals_use_the_original_priors_without_a_hidden_version_reset() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    restore_fresh(&mut conn,&reported_backup()).unwrap();
    let points = crate::expenditure_history_at(&conn,"alice",
        chrono::NaiveDate::from_ymd_opt(2026,10,1).unwrap(),"2026-10-02").unwrap();
    assert_eq!(points.first().unwrap().date,"2024-08-14");
    assert_eq!(points.iter().find(|p|p.date=="2026-09-28").unwrap().kcal,Some(2100.0));
    assert_eq!(points.iter().find(|p|p.date=="2026-09-29").unwrap().kcal,Some(2200.0));
}

#[test]
fn copying_a_pending_configuration_onto_existing_data_has_stable_import_identity() {
    let mut source = source();
    source.execute_batch("DELETE FROM targets; DELETE FROM goals; DELETE FROM logged_days;
        DELETE FROM log_nutrients; DELETE FROM log_entries; DELETE FROM weigh_ins;").unwrap();
    tracker_db::goals::set_goal(&mut source,"alice",0.0,1.5,0.8).unwrap();
    let backup = crate::import::backup(&source,"alice").unwrap();
    let mut conn = destination();
    conn.execute("INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
        VALUES ('bob-first','bob','2026-01-01T12:00:00Z','2026-01-01','UTC',80)",[]).unwrap();
    let prepared = prepare(&conn,"bob",&backup,&categories(&["programs"])).unwrap();
    transfer(&mut conn,"bob",&prepared,&Resolutions::default(),true).unwrap();
    assert_eq!(tracker_db::goals::current(&conn,"bob").unwrap().unwrap().started_on.as_deref(),Some("2026-01-01"));
    assert_eq!(transfer(&mut conn,"bob",&prepared,&Resolutions::default(),true).unwrap().changed(),0);
}
