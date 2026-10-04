use super::*;

#[tokio::test]
async fn administrator_export_and_access_deletion_are_password_authorized_and_scoped() {
    let fixture = Fixture::new(false);
    let (admin, _) = fixture.login().await;
    let response = fixture.request("POST", "/api/v1/admin/accounts", Some(&admin), Some(ORIGIN),
        serde_json::json!({"current_password":PASSWORD,"username":"export-user","temporary_password":"temporary export password"})).await;
    let user = json(response).await["user_id"].as_str().unwrap().to_owned();
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET must_change_password=0 WHERE user_id=?1",
            [&user],
        )
        .unwrap();
    fixture.conn().execute("INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg) VALUES ('export-weight',?1,'2026-01-01T12:00:00Z','2026-01-01','UTC',70)", [&user]).unwrap();
    let export_path = format!("/api/v1/admin/accounts/{user}/export");
    assert_eq!(
        fixture
            .request(
                "POST",
                &export_path,
                Some(&admin),
                Some(ORIGIN),
                serde_json::json!({"current_password":"incorrect password"})
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let response = fixture
        .request(
            "POST",
            &export_path,
            Some(&admin),
            Some(ORIGIN),
            serde_json::json!({"current_password":PASSWORD}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let exported = json(response).await;
    assert_eq!(exported["user_id"], user);
    assert_eq!(exported["tables"]["weigh_ins"][0]["id"], "export-weight");
    assert!(exported["tables"].get("auth_accounts").is_none());
    assert!(exported["tables"].get("auth_sessions").is_none());
    let login = fixture
        .request(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(ORIGIN),
            serde_json::json!({"username":"export-user","password":"temporary export password"}),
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
    assert_eq!(
        fixture
            .request(
                "POST",
                &export_path,
                Some(&cookie),
                Some(ORIGIN),
                serde_json::json!({"current_password":"temporary export password"})
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let delete_path = format!("/api/v1/admin/accounts/{user}/delete-access");
    assert_eq!(
        fixture
            .request(
                "POST",
                &delete_path,
                Some(&admin),
                Some(ORIGIN),
                serde_json::json!({"current_password":PASSWORD})
            )
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/auth/session",
                Some(&cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        fixture
            .conn()
            .query_row(
                "SELECT count(*) FROM auth_accounts WHERE user_id=?1",
                [&user],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    assert_eq!(
        fixture
            .conn()
            .query_row(
                "SELECT count(*) FROM weigh_ins WHERE user_id=?1",
                [&user],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/admin/accounts/legacy/delete-access",
                Some(&admin),
                Some(ORIGIN),
                serde_json::json!({"current_password":PASSWORD})
            )
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/admin/accounts",
                Some(&admin),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::OK
    );
}
