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
