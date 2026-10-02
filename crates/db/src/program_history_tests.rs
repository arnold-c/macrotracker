use super::*;

fn legacy_version() -> usize {
    MIGRATIONS
        .iter()
        .position(|sql| *sql == include_str!("program_history.sql"))
        .unwrap()
}

fn legacy() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    for sql in MIGRATIONS.iter().take(legacy_version()) {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", legacy_version())
        .unwrap();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('owner'),('other');
        INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
        VALUES ('first','owner','2024-08-14T12:00:00Z','2024-08-14','UTC',80),
               ('other-first','other','2020-01-01T12:00:00Z','2020-01-01','UTC',70);",
    )
    .unwrap();
    conn
}

#[test]
fn reported_three_row_history_is_repaired_without_losing_identity_or_targets() {
    let mut conn = legacy();
    conn.execute_batch("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,rate_percent_week,
        started_on,ended_on,prior_mean,prior_sd,target_weight_kg,updated_at)
        VALUES ('legacy','owner',0,1.5,0.8,-0.5,'0001-01-01','2026-09-28',2100,420,78,'2026-10-01T00:26:36Z'),
               ('zero-day','owner',0,1.5,0.8,-0.5,'2026-09-29','2026-09-28',2200,100,NULL,'2026-09-29T21:38:12Z'),
               ('ongoing','owner',0,1.5,0.8,-0.5,'2026-09-29',NULL,2200,100,78,'2026-10-01T00:26:49Z'),
               ('other-goal','other',0,1.5,0.8,NULL,'2025-01-01',NULL,2300,460,NULL,'2025-01-01T12:00:00Z');
        INSERT INTO targets(id,user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g)
        VALUES ('old-target','owner','legacy','2026-09-21',2000,120,64,236,28),
               ('version-target','owner','zero-day','2026-09-28',2100,120,64,261,29);").unwrap();
    let targets = || {
        conn.prepare("SELECT id,goal_id,calories FROM targets ORDER BY id")
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>>>()
            .unwrap()
    };
    let before_targets = targets();
    // End the immutable borrow before migration.
    let before: Vec<_> = conn
        .prepare("SELECT id,prior_mean,prior_sd,target_weight_kg,updated_at FROM goals ORDER BY id")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, Option<f64>>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>>>()
        .unwrap();
    migrate(&mut conn).unwrap();
    let programs = crate::programs::timeline(&conn, "owner", "2026-10-01").unwrap();
    assert_eq!(programs.len(), 2);
    assert_eq!(programs[0].id, "legacy");
    assert_eq!(programs[0].started_on, "2024-08-14");
    assert_eq!(programs[0].ended_on.as_deref(), Some("2026-09-28"));
    assert_eq!(programs[1].id, "ongoing");
    assert_eq!(programs[1].started_on, "2026-09-29");
    assert!(programs[1].ended_on.is_none());
    assert_eq!(
        conn.query_row(
            "SELECT started_on,ended_on,superseded FROM goals WHERE id='zero-day'",
            [],
            |r| Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)?
            ))
        )
        .unwrap(),
        (None, None, 1)
    );
    let after: Vec<_> = conn
        .prepare("SELECT id,prior_mean,prior_sd,target_weight_kg,updated_at FROM goals ORDER BY id")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, Option<f64>>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>>>()
        .unwrap();
    assert_eq!(before, after);
    let after_targets: Vec<_> = conn
        .prepare("SELECT id,goal_id,calories FROM targets ORDER BY id")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>>>()
        .unwrap();
    assert_eq!(before_targets, after_targets);
    assert!(
        conn.prepare("PRAGMA foreign_key_check")
            .unwrap()
            .query([])
            .unwrap()
            .next()
            .unwrap()
            .is_none()
    );
    migrate(&mut conn).unwrap();
    assert_eq!(
        crate::programs::timeline(&conn, "owner", "2026-10-01")
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        crate::programs::timeline(&conn, "other", "2026-10-01").unwrap()[1].started_on,
        "2025-01-01"
    );
}

#[test]
fn ambiguous_backwards_history_fails_atomically_instead_of_guessing_dates() {
    let mut conn = legacy();
    conn.execute_batch(
        "INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,ended_on)
        VALUES ('bad','owner',0,1.5,0.8,'2026-09-29','2026-09-20');",
    )
    .unwrap();
    assert!(migrate(&mut conn).is_err());
    assert_eq!(
        conn.query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        legacy_version()
    );
    assert_eq!(
        conn.query_row("SELECT ended_on FROM goals WHERE id='bad'", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "2026-09-20"
    );
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='goals_canonical'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn legacy_without_evidence_is_a_pending_configuration_not_a_fake_program() {
    let mut conn = legacy();
    conn.execute_batch(
        "INSERT INTO users(id) VALUES ('empty');
        INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on)
        VALUES ('pending','empty',0,1.5,0.8,'0001-01-01');",
    )
    .unwrap();
    migrate(&mut conn).unwrap();
    assert!(
        crate::goals::current(&conn, "empty")
            .unwrap()
            .unwrap()
            .started_on
            .is_none()
    );
    assert!(
        crate::programs::timeline(&conn, "empty", "2026-10-01")
            .unwrap()
            .is_empty()
    );
    conn.execute_batch(
        "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
        VALUES ('new','empty','2026-10-01T12:00:00Z','2026-10-01','UTC',80);",
    )
    .unwrap();
    assert_eq!(
        crate::goals::current(&conn, "empty")
            .unwrap()
            .unwrap()
            .started_on
            .as_deref(),
        Some("2026-10-01")
    );
}
