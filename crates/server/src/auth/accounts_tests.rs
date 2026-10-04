use super::*;
use serde_json::Value;

const TEMPORARY: &str = "another temporary password";
async fn provision(fixture: &Fixture, cookie: &str, username: &str, admin: bool) -> String {
    let response = fixture.request("POST", "/api/v1/admin/accounts", Some(cookie), Some(ORIGIN),
        serde_json::json!({"current_password":PASSWORD,"username":username,"temporary_password":TEMPORARY,"is_admin":admin})).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let account = json(response).await;
    assert!(account.get("password_hash").is_none());
    assert_eq!(account["must_change_password"], true);
    let id = account["user_id"].as_str().unwrap();
    assert_eq!(uuid::Uuid::parse_str(id).unwrap().get_version_num(), 7);
    id.to_owned()
}
async fn login_as(fixture: &Fixture, username: &str, password: &str) -> String {
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(ORIGIN),
            serde_json::json!({"username":username,"password":password}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn provisioning_is_uuid_scoped_and_new_users_must_change_their_temporary_password() {
    let fixture = Fixture::new(false);
    let (admin, _) = fixture.login().await;
    let user = provision(&fixture, &admin, "bob", false).await;
    let cookie = login_as(&fixture, "BOB", TEMPORARY).await;
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/weigh-ins",
                Some(&cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let response = fixture.request("POST", "/api/v1/auth/password", Some(&cookie), Some(ORIGIN),
        serde_json::json!({"current_password":TEMPORARY,"new_password":"bob permanent password"})).await;
    assert_eq!(response.status(), StatusCode::OK);
    let account = json(response).await;
    assert_eq!(account["user_id"], user);
    assert_eq!(account["is_admin"], false);
    let cookie = login_as(&fixture, "bob", "bob permanent password").await;
    let weights = json(
        fixture
            .request(
                "GET",
                "/api/v1/weigh-ins",
                Some(&cookie),
                None,
                serde_json::Value::Null,
            )
            .await,
    )
    .await;
    assert_eq!(weights, serde_json::json!([]));
    let exported = json(
        fixture
            .request(
                "GET",
                "/api/v1/data/export",
                Some(&cookie),
                None,
                serde_json::Value::Null,
            )
            .await,
    )
    .await;
    assert_eq!(exported["user_id"], user);
    assert!(
        exported["tables"]["weigh_ins"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/admin/accounts",
                Some(&cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/ai/keys",
                Some(&cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/ai/logs",
                Some(&cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn multiple_admins_can_assign_roles_and_permissions_change_in_existing_sessions() {
    let fixture = Fixture::new(false);
    let (admin, _) = fixture.login().await;
    let user = provision(&fixture, &admin, "bob", false).await;
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET must_change_password=0 WHERE user_id=?1",
            [&user],
        )
        .unwrap();
    let bob = login_as(&fixture, "bob", TEMPORARY).await;
    let path = format!("/api/v1/admin/accounts/{user}/role");
    let response = fixture
        .request(
            "POST",
            &path,
            Some(&admin),
            Some(ORIGIN),
            serde_json::json!({"current_password":PASSWORD,"is_admin":true}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/admin/accounts",
                Some(&bob),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::OK
    );
    let response = fixture
        .request(
            "POST",
            "/api/v1/admin/accounts/legacy/role",
            Some(&bob),
            Some(ORIGIN),
            serde_json::json!({"current_password":TEMPORARY,"is_admin":false}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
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
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/ai/keys",
                Some(&admin),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/admin/accounts/legacy/restore",
                Some(&admin),
                Some(ORIGIN),
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/weigh-ins",
                Some(&admin),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::OK
    );
    let mut conn = fixture.conn();
    ensure_account(&mut conn, "legacy", || {
        panic!("No bootstrap after demoting original administrator")
    })
    .unwrap();
}

#[tokio::test]
// All three refusals must retain the account, role and usable actor session.
async fn last_admin_demotion_disabling_and_access_deletion_roll_back() {
    let fixture = Fixture::new(false);
    let (cookie, _) = fixture.login().await;
    for (suffix, body) in [
        (
            "role",
            serde_json::json!({"current_password":PASSWORD,"is_admin":false}),
        ),
        (
            "status",
            serde_json::json!({"current_password":PASSWORD,"disabled":true}),
        ),
        (
            "delete-access",
            serde_json::json!({"current_password":PASSWORD}),
        ),
    ] {
        let response = fixture
            .request(
                "POST",
                &format!("/api/v1/admin/accounts/legacy/{suffix}"),
                Some(&cookie),
                Some(ORIGIN),
                body,
            )
            .await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(json(response).await["code"], "last_admin");
    }
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/admin/accounts",
                Some(&cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT is_admin FROM auth_accounts", [], |r| r
                .get::<_, bool>(0))
            .unwrap(),
        true
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM auth_accounts", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn concurrent_admin_demotions_cannot_remove_the_last_administrator() {
    let fixture = Fixture::new(false);
    let (first, _) = fixture.login().await;
    let user = provision(&fixture, &first, "second-admin", true).await;
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET must_change_password=0 WHERE user_id=?1",
            [&user],
        )
        .unwrap();
    let second = login_as(&fixture, "second-admin", TEMPORARY).await;
    // Separate rate-limit state simulates independent in-flight administrative
    // operations; the SQLite transaction must enforce the invariant itself.
    let other_state = AuthState {
        attempts: Default::default(),
        hashing: Arc::new(Semaphore::new(1)),
        ..fixture.state.clone()
    };
    let first_session = session(
        &fixture.state,
        &HeaderMap::from_iter([(header::COOKIE, first.parse().unwrap())]),
    )
    .await
    .unwrap();
    let second_session = session(
        &fixture.state,
        &HeaderMap::from_iter([(header::COOKIE, second.parse().unwrap())]),
    )
    .await
    .unwrap();
    let a = accounts::mutate::<_, AuthError>(
        fixture.state.clone(),
        first_session,
        PASSWORD.into(),
        |tx| {
            tx.execute(
                "UPDATE auth_accounts SET is_admin=0 WHERE user_id='legacy'",
                [],
            )?;
            Ok(())
        },
    );
    let b = accounts::mutate::<_, AuthError>(
        other_state,
        second_session,
        TEMPORARY.into(),
        move |tx| {
            tx.execute(
                "UPDATE auth_accounts SET is_admin=0 WHERE user_id=?1",
                [user],
            )?;
            Ok(())
        },
    );
    let (a, b) = tokio::join!(a, b);
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert_eq!(
        fixture
            .conn()
            .query_row(
                "SELECT count(*) FROM auth_accounts WHERE is_admin=1 AND disabled=0",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn account_recovery_revokes_sessions_and_disable_preserves_data() {
    let fixture = Fixture::new(false);
    let (admin, _) = fixture.login().await;
    let user = provision(&fixture, &admin, "bob", false).await;
    fixture.conn().execute("INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg) VALUES ('bob-weight',?1,'2026-01-01T12:00:00Z','2026-01-01','UTC',78)", [&user]).unwrap();
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET must_change_password=0 WHERE user_id=?1",
            [&user],
        )
        .unwrap();
    let bob = login_as(&fixture, "bob", TEMPORARY).await;
    let response = fixture.request("POST", &format!("/api/v1/admin/accounts/{user}/password"), Some(&admin), Some(ORIGIN),
        serde_json::json!({"current_password":PASSWORD,"temporary_password":"reset temporary password"})).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/auth/session",
                Some(&bob),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let reset = login_as(&fixture, "bob", "reset temporary password").await;
    assert_eq!(
        json(
            fixture
                .request(
                    "GET",
                    "/api/v1/auth/session",
                    Some(&reset),
                    None,
                    serde_json::Value::Null
                )
                .await
        )
        .await["must_change_password"],
        true
    );
    let response = fixture
        .request(
            "POST",
            &format!("/api/v1/admin/accounts/{user}/status"),
            Some(&admin),
            Some(ORIGIN),
            serde_json::json!({"current_password":PASSWORD,"disabled":true}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/auth/session",
                Some(&reset),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(ORIGIN),
                serde_json::json!({"username":"bob","password":"reset temporary password"})
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM users WHERE id=?1", [&user], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT kg FROM weigh_ins WHERE user_id=?1", [user], |r| r
                .get::<_, f64>(
                0
            ))
            .unwrap(),
        78.0
    );
}

#[tokio::test]
async fn concurrent_sessions_isolate_reads_writes_foreign_ids_and_portable_imports() {
    let fixture = Fixture::new(false);
    let (alice, _) = fixture.login().await;
    let user = provision(&fixture, &alice, "bob", false).await;
    let conn = fixture.conn();
    conn.execute(
        "UPDATE auth_accounts SET must_change_password=0 WHERE user_id=?1",
        [&user],
    )
    .unwrap();
    conn.execute_batch("INSERT INTO foods(id,user_id,source,name) VALUES ('secret-food','legacy','custom','Alice private food');
        INSERT INTO portions(id,food_id,name,grams) VALUES ('secret-portion','secret-food','1 serving',100);
        INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('secret-food','energy',123);
        INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('alice-entry','legacy','secret-food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');").unwrap();
    let bob = login_as(&fixture, "bob", TEMPORARY).await;
    let (a, b) = tokio::join!(
        fixture.request("GET", "/api/v1/weigh-ins", Some(&alice), None, Value::Null),
        fixture.request("GET", "/api/v1/weigh-ins", Some(&bob), None, Value::Null)
    );
    assert_eq!(json(a).await.as_array().unwrap().len(), 1);
    assert_eq!(json(b).await, serde_json::json!([]));
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/foods/secret-food",
                Some(&bob),
                None,
                Value::Null
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/recipes/secret-food",
                Some(&bob),
                None,
                Value::Null
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let entry = serde_json::json!({"food_id":"secret-food","portion_id":"secret-portion","quantity":1,
        "eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
    assert_eq!(
        fixture
            .request("POST", "/api/v1/diary", Some(&bob), Some(ORIGIN), entry)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    let recipe = serde_json::json!({"name":"Stolen recipe","cooked_grams":100,"servings":1,
        "ingredients":[{"food_id":"secret-food","portion_id":"secret-portion","quantity":1}]});
    assert_eq!(
        fixture
            .request("POST", "/api/v1/recipes", Some(&bob), Some(ORIGIN), recipe)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        fixture
            .request(
                "DELETE",
                "/api/v1/weigh-ins/old-weight",
                Some(&bob),
                Some(ORIGIN),
                Value::Null
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        fixture
            .request(
                "DELETE",
                "/api/v1/diary/alice-entry",
                Some(&bob),
                Some(ORIGIN),
                Value::Null
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let backup = crate::personal_export::backup(&conn, "legacy").unwrap();
    let recovery = serde_json::json!({"backup":backup,"confirmation":"RESTORE"});
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/data/restore",
                Some(&bob),
                Some(ORIGIN),
                recovery
            )
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    let personal = serde_json::json!({"backup":backup,"categories":["diary","library","weights"],"confirmation":"IMPORT"});
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/data/personal/import",
                Some(&bob),
                Some(ORIGIN),
                personal
            )
            .await
            .status(),
        StatusCode::OK
    );
    let copied: String = conn
        .query_row(
            "SELECT food_id FROM log_entries WHERE user_id=?1",
            [&user],
            |r| r.get(0),
        )
        .unwrap();
    assert_ne!(copied, "secret-food");
    assert_eq!(
        conn.query_row("SELECT user_id FROM foods WHERE id=?1", [copied], |r| {
            r.get::<_, String>(0)
        })
        .unwrap(),
        user
    );
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/data/reset",
                Some(&bob),
                Some(ORIGIN),
                serde_json::json!({"confirmation":"RESET"})
            )
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM log_entries WHERE user_id='legacy'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM weigh_ins WHERE user_id='legacy'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}

#[tokio::test]
async fn administrative_mutations_require_origin_current_password_and_strict_fields() {
    let fixture = Fixture::new(false);
    let (admin, _) = fixture.login().await;
    let body = serde_json::json!({"current_password":PASSWORD,"username":"bob","temporary_password":TEMPORARY,"is_admin":false});
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/admin/accounts",
                Some(&admin),
                None,
                body.clone()
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let mut wrong = body.clone();
    wrong["current_password"] = "wrong".into();
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/admin/accounts",
                Some(&admin),
                Some(ORIGIN),
                wrong
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let mut injected = body;
    injected["user_id"] = "legacy".into();
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/admin/accounts",
                Some(&admin),
                Some(ORIGIN),
                injected
            )
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let _ = provision(&fixture, &admin, "bob", false).await;
    let response = fixture.request("POST", "/api/v1/admin/accounts", Some(&admin), Some(ORIGIN),
        serde_json::json!({"current_password":PASSWORD,"username":"BOB","temporary_password":TEMPORARY})).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM auth_accounts", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[tokio::test]
async fn administrators_cannot_remove_their_current_account_when_another_admin_exists() {
    let fixture = Fixture::new(false);
    let (actor, _) = fixture.login().await;
    let other = provision(&fixture, &actor, "remaining-admin", true).await;
    fixture
        .conn()
        .execute(
            "UPDATE auth_accounts SET must_change_password=0 WHERE user_id=?1",
            [&other],
        )
        .unwrap();
    let other_cookie = login_as(&fixture, "remaining-admin", TEMPORARY).await;
    let before = crate::personal_export::backup(&fixture.conn(), "legacy").unwrap();
    for (suffix, body) in [
        (
            "status",
            serde_json::json!({"current_password":PASSWORD,"disabled":true}),
        ),
        (
            "delete-access",
            serde_json::json!({"current_password":PASSWORD}),
        ),
    ] {
        let response = fixture
            .request(
                "POST",
                &format!("/api/v1/admin/accounts/legacy/{suffix}"),
                Some(&actor),
                Some(ORIGIN),
                body,
            )
            .await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(json(response).await["code"], "current_account");
    }
    assert_eq!(
        crate::personal_export::backup(&fixture.conn(), "legacy").unwrap(),
        before
    );
    assert_eq!(
        fixture
            .conn()
            .query_row(
                "SELECT count(*) FROM auth_accounts WHERE is_admin=1 AND disabled=0",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        2
    );
    for cookie in [&actor, &other_cookie] {
        assert_eq!(
            fixture
                .request(
                    "GET",
                    "/api/v1/admin/accounts",
                    Some(cookie),
                    None,
                    Value::Null
                )
                .await
                .status(),
            StatusCode::OK
        );
    }

    // The rule is about the actor, not everyone with an unexpired session.
    assert_eq!(
        fixture
            .request(
                "POST",
                &format!("/api/v1/admin/accounts/{other}/status"),
                Some(&actor),
                Some(ORIGIN),
                serde_json::json!({"current_password":PASSWORD,"disabled":true})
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
                Some(&other_cookie),
                None,
                Value::Null
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/admin/accounts",
                Some(&actor),
                None,
                Value::Null
            )
            .await
            .status(),
        StatusCode::OK
    );
}
