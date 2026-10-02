use super::*;

fn seed(database: &Path) {
    let conn = tracker_db::open(database).unwrap();
    conn.execute_batch("INSERT INTO users(id) VALUES ('owner'),('other');
        INSERT INTO foods(id,user_id,source,source_id,name) VALUES
            ('catalogue',NULL,'cnf','42','Banana'),
            ('unused',NULL,'cnf','43','Unused catalogue food'),
            ('private','other','custom',NULL,'Other user food');
        INSERT INTO portions(id,food_id,name,grams) VALUES ('portion','catalogue','1 banana',118);
        INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('catalogue','energy',89);
        INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','owner','catalogue','portion',2,236,'2026-01-01T12:00:00Z','2026-01-01','UTC');
        INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',210);
        INSERT INTO auth_accounts(user_id,username,password_hash,is_admin) VALUES ('owner','admin','not-exported',1);
        INSERT INTO auth_sessions(token_hash,user_id,created_at,expires_at) VALUES ('not-exported','owner',1,9999999999);
        INSERT INTO preferences(user_id,weight_unit,week_start) VALUES ('owner','lb','sunday');").unwrap();
}

#[test]
fn disaster_backup_restores_without_catalogues_or_credentials() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.sqlite");
    seed(&source);
    let backups = directory.path().join("backup folder");
    let first = write_backup(&source, "owner", &backups).unwrap();
    let second = write_backup(&source, "owner", &backups).unwrap();
    assert_ne!(first, second);
    let json = fs::read_to_string(&first).unwrap();
    assert!(
        !json.contains("not-exported")
            && !json.contains("auth_accounts")
            && !json.contains("auth_sessions")
    );
    assert!(!json.contains("Unused catalogue") && !json.contains("Other user food"));
    let destination = directory.path().join("recovered.sqlite");
    assert_eq!(restore_backup(&destination, &first).unwrap(), "owner");
    let conn = existing(&destination).unwrap();
    let diary = tracker_db::diary::entries_for_day(&conn, "owner", "2026-01-01").unwrap();
    assert_eq!(diary.len(), 1);
    assert_eq!(diary[0].food_name, "Banana");
    assert_eq!(diary[0].grams, 236.0);
    assert_eq!(diary[0].nutrients.len(), 1);
    assert_eq!(diary[0].nutrients[0].key, "energy");
    assert_eq!(diary[0].nutrients[0].amount, 210.0);
    assert_eq!(
        tracker_db::foods::nutrients(&conn, "catalogue").unwrap(),
        vec![("energy".into(), 89.0)]
    );
    assert_eq!(
        tracker_db::preferences::week_start(&conn, "owner").unwrap(),
        "sunday"
    );
    for table in ["auth_accounts", "auth_sessions"] {
        assert_eq!(
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    assert!(restore_backup(&destination, &first).is_err());
    assert_eq!(fs::read_to_string(&first).unwrap(), json);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&first).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&destination).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&backups).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}

#[test]
fn backup_and_restore_fail_without_publishing_incomplete_files() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing.sqlite");
    let backups = directory.path().join("backups");
    assert!(write_backup(&missing, "owner", &backups).is_err());
    assert!(!missing.exists() && !backups.exists());
    let source = directory.path().join("source.sqlite");
    seed(&source);
    assert!(write_backup(&source, "wrong-owner", &backups).is_err());
    assert!(!backups.exists());
    let file = write_backup(&source, "owner", &backups).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    json["tables"]["log_entries"][0]["food_id"] = "missing-food".into();
    fs::write(&file, json.to_string()).unwrap();
    let destination = directory.path().join("failed.sqlite");
    assert!(restore_backup(&destination, &file).is_err());
    assert!(!destination.exists());
}

#[test]
fn cron_schedules_validate_and_quote_paths() {
    let line = cron_entry(
        Path::new("/opt/tracker server"),
        Path::new("/data/tracker.sqlite"),
        "owner",
        Path::new("/backups/owner's 100% backups"),
        "02:30",
        "daily",
        None,
    )
    .unwrap();
    assert_eq!(
        line,
        "30 2 * * * '/opt/tracker server' backup --database '/data/tracker.sqlite' --user-id 'owner' --output-dir '/backups/owner'\"'\"'s 100\\% backups'"
    );
    let weekly = cron_entry(
        Path::new("/server"),
        Path::new("/db"),
        "owner",
        Path::new("/backups"),
        "23:59",
        "weekly",
        Some("6"),
    )
    .unwrap();
    assert!(weekly.starts_with("59 23 * * 6 "));
    for (time, frequency, weekday) in [
        ("24:00", "daily", None),
        ("02:60", "daily", None),
        ("2:30", "daily", None),
        ("02:30", "weekly", None),
        ("02:30", "weekly", Some("7")),
        ("02:30", "daily", Some("1")),
        ("02:30", "bogus", None),
    ] {
        assert!(
            cron_entry(
                Path::new("/server"),
                Path::new("/db"),
                "owner",
                Path::new("/backups"),
                time,
                frequency,
                weekday
            )
            .is_err()
        );
    }
    assert!(
        cron_entry(
            Path::new("server"),
            Path::new("/db"),
            "owner",
            Path::new("/backups"),
            "02:30",
            "daily",
            None
        )
        .is_err()
    );
    assert!(cron_quote("bad\ncron").is_err());
    assert!(cron_quote("bad\\%cron").is_err());
}

#[test]
fn maintenance_never_accepts_password_arguments_or_ambiguous_options() {
    let args = |values: &[&str]| values.iter().map(|v| v.to_string()).collect::<Vec<_>>();
    assert!(parse_options(&args(&["--password", "secret"]), &["database", "user-id"]).is_err());
    assert!(
        parse_options(
            &args(&["--database", "a", "--database", "b"]),
            &["database"]
        )
        .is_err()
    );
    assert!(parse_options(&args(&["--database"]), &["database"]).is_err());
    assert!(run(args(&["recover-admin"])).is_err());
    assert!(run(args(&["backpu"])).is_err());
    assert!(!run(vec![]).unwrap());
    assert!(!run(args(&["--with-pass-cli"])).unwrap());
}
