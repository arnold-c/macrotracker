use super::*;

#[test]
fn database_rejects_invalid_dates_and_overlaps_including_direct_sql() {
    let conn = crate::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('owner'),('other')", [])
        .unwrap();
    for (start, end) in [
        ("0001-01-01", None),
        ("0000-12-31", None),
        ("2026-02-30", None),
        ("2026-09-29", Some("2026-09-28")),
        ("2026-09-29", Some("2026-02-30")),
    ] {
        assert!(conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,ended_on)
            VALUES ('bad','owner',0,1.5,0.8,?1,?2)",params![start,end]).is_err());
    }
    conn.execute(
        "INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,ended_on)
        VALUES ('first','owner',0,1.5,0.8,'2026-09-01','2026-09-28')",
        [],
    )
    .unwrap();
    for start in ["2026-09-01", "2026-09-15", "2026-09-28"] {
        assert!(
            conn.execute(
                "INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on)
            VALUES ('overlap','owner',0,1.5,0.8,?1)",
                [start]
            )
            .is_err()
        );
    }
    conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on)
        VALUES ('next','owner',0,1.5,0.8,'2026-09-29'),('other-goal','other',0,1.5,0.8,'2026-09-29')",[]).unwrap();
    assert!(
        conn.execute(
            "UPDATE goals SET ended_on='2026-09-29' WHERE id='first'",
            []
        )
        .is_err()
    );
    assert!(
        conn.execute(
            "UPDATE goals SET started_on='2026-09-28' WHERE id='next'",
            []
        )
        .is_err()
    );
    assert!(
        conn.execute("UPDATE goals SET superseded=1 WHERE id='next'", [])
            .is_err()
    );
    assert_eq!(timeline(&conn, "owner", "2026-10-01").unwrap().len(), 2);
}

#[test]
fn same_day_creation_fails_without_changing_the_current_program() {
    let mut conn = crate::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('owner')", [])
        .unwrap();
    let prior = tracker_core::expenditure::Prior::new(2200.0, 100.0).unwrap();
    let id = crate::goals::start_program(
        &mut conn,
        &crate::goals::ProgramInput {
            start: crate::goals::ProgramStart::Confirmed {
                started_on: "2026-09-29",
                prior: prior,
                target_weight_kg: None,
            },
            ..crate::goals::ProgramInput::configuration("owner", Some(-0.5), None, 1.5, 0.8)
        },
    )
    .unwrap();
    assert!(
        crate::goals::start_program(
            &mut conn,
            &crate::goals::ProgramInput {
                start: crate::goals::ProgramStart::Confirmed {
                    started_on: "2026-09-29",
                    prior: prior,
                    target_weight_kg: None
                },
                ..crate::goals::ProgramInput::configuration("owner", Some(-0.5), None, 1.5, 0.8)
            }
        )
        .is_err()
    );
    assert!(set_target_weight(&conn, "owner", &id, 78.0).unwrap());
    assert_eq!(timeline(&conn, "owner", "2026-10-01").unwrap().len(), 1);
    assert_eq!(
        crate::goals::current(&conn, "owner").unwrap().unwrap().id,
        id
    );
}

#[test]
fn pending_configuration_is_bound_by_diary_or_completeness_as_well_as_weights() {
    for table in ["log_entries", "logged_days"] {
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('owner')", [])
            .unwrap();
        crate::goals::start_program(
            &mut conn,
            &crate::goals::ProgramInput::configuration("owner", Some(0.0), None, 1.5, 0.8),
        )
        .unwrap();
        assert!(
            crate::goals::current(&conn, "owner")
                .unwrap()
                .unwrap()
                .started_on
                .is_none()
        );
        if table == "log_entries" {
            conn.execute_batch("INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
                INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
                VALUES ('entry','owner','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');").unwrap();
        } else {
            conn.execute("INSERT INTO logged_days(user_id,local_date,complete) VALUES ('owner','2026-01-01',1)",[]).unwrap();
        }
        assert_eq!(
            crate::goals::current(&conn, "owner")
                .unwrap()
                .unwrap()
                .started_on
                .as_deref(),
            Some("2026-01-01")
        );
    }
}
