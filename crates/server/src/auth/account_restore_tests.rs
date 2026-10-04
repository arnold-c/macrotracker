use super::*;
use serde_json::Value;

const USER_PASSWORD: &str = "synthetic restore password";

async fn account(fixture: &Fixture, admin: &str, username: &str) -> (String, String) {
    let created = fixture
        .request(
            "POST",
            "/api/v1/admin/accounts",
            Some(admin),
            Some(ORIGIN),
            serde_json::json!({"current_password": PASSWORD, "username": username,
            "temporary_password": USER_PASSWORD}),
        )
        .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let user = json(created).await["user_id"].as_str().unwrap().to_owned();
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET must_change_password=0 WHERE user_id=?1",
            [&user],
        )
        .unwrap();
    fixture
        .conn()
        .execute(
            "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
        VALUES (?1,?1,'2026-01-02T12:00:00Z','2026-01-02','UTC',60)",
            [&user],
        )
        .unwrap();
    fixture
        .conn()
        .execute(
            "INSERT OR IGNORE INTO preferences(user_id) VALUES (?1)",
            [&user],
        )
        .unwrap();
    let login = fixture
        .request(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(ORIGIN),
            serde_json::json!({"username":username,"password":USER_PASSWORD}),
        )
        .await;
    assert_eq!(login.status(), StatusCode::OK);
    let cookie = login.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    (user, cookie)
}

fn weight(fixture: &Fixture, user: &str) -> f64 {
    fixture
        .conn()
        .query_row("SELECT kg FROM weigh_ins WHERE user_id=?1", [user], |row| {
            row.get(0)
        })
        .unwrap()
}

#[tokio::test]
async fn ordinary_recovery_is_owner_scoped_reviewed_and_preserves_access() {
    let fixture = Fixture::new(false);
    let (admin, _) = fixture.login().await;
    let (user, cookie) = account(&fixture, &admin, "restore-user").await;
    let backup = crate::personal_export::backup(&fixture.conn(), &user).unwrap();
    let foreign = crate::personal_export::backup(&fixture.conn(), "legacy").unwrap();
    fixture
        .conn()
        .execute("UPDATE weigh_ins SET kg=61 WHERE user_id=?1", [&user])
        .unwrap();

    for (cookie, origin, backup, status) in [
        (None, Some(ORIGIN), backup.clone(), StatusCode::UNAUTHORIZED),
        (
            Some(cookie.as_str()),
            None,
            backup.clone(),
            StatusCode::FORBIDDEN,
        ),
        (
            Some(cookie.as_str()),
            Some(ORIGIN),
            foreign,
            StatusCode::BAD_REQUEST,
        ),
    ] {
        assert_eq!(
            fixture
                .request(
                    "POST",
                    "/api/v1/data/restore/preview",
                    cookie,
                    origin,
                    serde_json::json!({"backup":backup})
                )
                .await
                .status(),
            status
        );
    }
    let preview = fixture
        .request(
            "POST",
            "/api/v1/data/restore/preview",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::json!({"backup":backup}),
        )
        .await;
    assert_eq!(preview.status(), StatusCode::OK);
    assert_eq!(json(preview).await["conflict_total"], 1);
    assert_eq!(weight(&fixture, &user), 61.0);
    let unresolved = fixture
        .request(
            "POST",
            "/api/v1/data/restore",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::json!({"backup":backup,"confirmation":"RESTORE"}),
        )
        .await;
    assert_eq!(unresolved.status(), StatusCode::BAD_REQUEST);
    assert_eq!(weight(&fixture, &user), 61.0);
    let restored = fixture.request("POST", "/api/v1/data/restore", Some(&cookie), Some(ORIGIN),
        serde_json::json!({"backup":backup,"confirmation":"RESTORE","resolutions":{"default":"replace"}})).await;
    assert_eq!(restored.status(), StatusCode::OK);
    assert_eq!(weight(&fixture, &user), 60.0);
    assert_eq!(weight(&fixture, "legacy"), 70.0);
    let session = fixture
        .request(
            "GET",
            "/api/v1/auth/session",
            Some(&cookie),
            None,
            Value::Null,
        )
        .await;
    assert_eq!(session.status(), StatusCode::OK);
    let session = json(session).await;
    assert_eq!(session["is_admin"], false);
    assert_eq!(session["user_id"], user);
    assert_eq!(session["must_change_password"], false);
}

#[tokio::test]
async fn administrator_recovery_is_targeted_reauthenticated_and_atomic() {
    let fixture = Fixture::new(false);
    let (admin, _) = fixture.login().await;
    let (user, cookie) = account(&fixture, &admin, "target-user").await;
    let (other, _) = account(&fixture, &admin, "other-user").await;
    let backup = crate::personal_export::backup(&fixture.conn(), &user).unwrap();
    let foreign = crate::personal_export::backup(&fixture.conn(), &other).unwrap();
    fixture
        .conn()
        .execute("UPDATE weigh_ins SET kg=61 WHERE user_id=?1", [&user])
        .unwrap();
    let path = format!("/api/v1/admin/accounts/{user}/restore");
    let preview_path = format!("{path}/preview");
    assert_eq!(fixture.request("POST", &path, Some(&admin), Some(ORIGIN),
        serde_json::json!({"backup":backup,"current_password":PASSWORD,"confirmation":"IMPORT"}))
        .await.status(), StatusCode::BAD_REQUEST);
    for endpoint in [&path, &preview_path] {
        for (cookie, origin, password, status) in [
            (None, Some(ORIGIN), PASSWORD, StatusCode::UNAUTHORIZED),
            (
                Some(cookie.as_str()),
                Some(ORIGIN),
                USER_PASSWORD,
                StatusCode::FORBIDDEN,
            ),
            (Some(admin.as_str()), None, PASSWORD, StatusCode::FORBIDDEN),
            (
                Some(admin.as_str()),
                Some(ORIGIN),
                "incorrect password",
                StatusCode::UNAUTHORIZED,
            ),
        ] {
            assert_eq!(
                fixture
                    .request(
                        "POST",
                        endpoint,
                        cookie,
                        origin,
                        serde_json::json!({
                            "backup":backup,"current_password":password,"confirmation":"RESTORE",
                            "resolutions":{"default":"replace"}
                        })
                    )
                    .await
                    .status(),
                status
            );
        }
    }
    // Separate credential-denial probes from merge scenarios; the production
    // attempt budget is deliberately small and remains unchanged.
    fixture.state.attempts.lock().unwrap().clear();
    let request = |backup: Value| {
        serde_json::json!({
            "backup":backup,"current_password":PASSWORD,"confirmation":"RESTORE"
        })
    };
    assert_eq!(
        fixture
            .request(
                "POST",
                &preview_path,
                Some(&admin),
                Some(ORIGIN),
                request(foreign)
            )
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/admin/accounts/missing/restore/preview",
                Some(&admin),
                Some(ORIGIN),
                request(backup.clone())
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let preview = fixture
        .request(
            "POST",
            &preview_path,
            Some(&admin),
            Some(ORIGIN),
            request(backup.clone()),
        )
        .await;
    assert_eq!(preview.status(), StatusCode::OK);
    assert_eq!(json(preview).await["conflict_total"], 1);
    assert_eq!(weight(&fixture, &user), 61.0);
    assert_eq!(
        fixture
            .request(
                "POST",
                &path,
                Some(&admin),
                Some(ORIGIN),
                request(backup.clone())
            )
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(weight(&fixture, &user), 61.0);

    // A new role check is required at confirmation, not just at preview.
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET is_admin=0 WHERE user_id='legacy'",
            [],
        )
        .unwrap();
    assert_eq!(
        fixture
            .request(
                "POST",
                &path,
                Some(&admin),
                Some(ORIGIN),
                request(backup.clone())
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET is_admin=1 WHERE user_id='legacy'",
            [],
        )
        .unwrap();

    // Force a late SQLite failure after an earlier preference replacement.
    let before = crate::personal_export::backup(&fixture.conn(), &user).unwrap();
    let mut invalid = backup.clone();
    invalid["tables"]["preferences"][0]["week_start_day"] = 3.into();
    invalid["tables"]["weigh_ins"][0]["kg"] = (-1).into();
    let mut invalid_request = request(invalid);
    invalid_request["resolutions"] = serde_json::json!({"default":"replace"});
    assert_eq!(
        fixture
            .request("POST", &path, Some(&admin), Some(ORIGIN), invalid_request)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        crate::personal_export::backup(&fixture.conn(), &user).unwrap(),
        before
    );

    let mut apply = request(backup);
    apply["resolutions"] = serde_json::json!({"default":"replace"});
    let result = fixture
        .request("POST", &path, Some(&admin), Some(ORIGIN), apply)
        .await;
    assert_eq!(result.status(), StatusCode::OK);
    assert!(json(result).await["rows"].as_u64().unwrap() > 0);
    assert_eq!(weight(&fixture, &user), 60.0);
    assert_eq!(weight(&fixture, &other), 60.0);
    assert_eq!(weight(&fixture, "legacy"), 70.0);
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/auth/session",
                Some(&cookie),
                None,
                Value::Null
            )
            .await
            .status(),
        StatusCode::OK
    );
}
