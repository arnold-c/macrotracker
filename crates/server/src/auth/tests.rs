use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request as HttpRequest,
};
use tower::ServiceExt;

#[path = "account_export_tests.rs"]
mod account_export;
#[path = "accounts_tests.rs"]
mod account_management;
#[path = "account_restore_tests.rs"]
mod account_restore;
#[path = "sharing_tests.rs"]
mod sharing;

const PASSWORD: &str = "initial test password";
const ORIGIN: &str = "https://fitness.example.test";

struct Fixture {
    _directory: tempfile::TempDir,
    state: AuthState,
    router: Router,
}
impl Fixture {
    fn new(must_change: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&path).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('legacy')", [])
            .unwrap();
        conn.execute("INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg) VALUES ('old-weight','legacy','2026-01-01T12:00:00Z','2026-01-01','UTC',70)", []).unwrap();
        bootstrap_account(
            &mut conn,
            "legacy",
            &Bootstrap {
                username: "username".into(),
                password: PASSWORD.into(),
            },
        )
        .unwrap();
        if !must_change {
            conn.execute("UPDATE auth_accounts SET must_change_password=0", [])
                .unwrap();
        }
        let app = AppState {
            database: Arc::new(path),
        };
        let state = AuthState {
            app: app.clone(),
            origin: ORIGIN.into(),
            secure: true,
            dummy_hash: hash_password("dummy password never accepted")
                .unwrap()
                .into(),
            attempts: Default::default(),
            hashing: Arc::new(Semaphore::new(1)),
        };
        let router = protect(crate::application::app(app), state.clone());
        Self {
            _directory: directory,
            state,
            router,
        }
    }
    fn conn(&self) -> tracker_db::rusqlite::Connection {
        tracker_db::open_existing(&self.state.app.database).unwrap()
    }
    async fn request(
        &self,
        method: &str,
        path: &str,
        cookie: Option<&str>,
        origin: Option<&str>,
        body: serde_json::Value,
    ) -> Response {
        let mut request = HttpRequest::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        self.router
            .clone()
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap()
    }
    async fn login(&self) -> (String, serde_json::Value) {
        let response = self
            .request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(ORIGIN),
                serde_json::json!({"username":"username","password":PASSWORD}),
            )
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        let header = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(
            header.contains("Secure")
                && header.contains("HttpOnly")
                && header.contains("SameSite=Strict")
        );
        assert!(header.contains("Path=/") && !header.contains("Domain="));
        let cookie = header.split(';').next().unwrap().to_owned();
        (cookie, json(response).await)
    }
}
async fn json(response: Response) -> serde_json::Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap()
}

#[tokio::test]
async fn local_recovery_revokes_sessions_preserves_data_and_requires_password_change() {
    let fixture = Fixture::new(false);
    let (first, _) = fixture.login().await;
    let (second, _) = fixture.login().await;
    let mut conn = fixture.conn();
    let backup = crate::personal_export::backup(&conn, "legacy").unwrap();
    conn.execute("UPDATE auth_accounts SET disabled=1", [])
        .unwrap();
    assert_eq!(
        recover_admin(&mut conn, "legacy", "recovered temporary password").unwrap(),
        "username"
    );
    assert_eq!(
        crate::personal_export::backup(&conn, "legacy").unwrap(),
        backup
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM auth_sessions", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    for cookie in [&first, &second] {
        assert_eq!(
            fixture
                .request(
                    "GET",
                    "/api/v1/auth/session",
                    Some(cookie),
                    None,
                    serde_json::Value::Null
                )
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(ORIGIN),
            serde_json::json!({"username":"username", "password":PASSWORD}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(ORIGIN),
            serde_json::json!({"username":"username", "password":"recovered temporary password"}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(json(response).await["must_change_password"], true);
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
        serde_json::json!({"current_password":"recovered temporary password", "new_password":"permanent recovered password"})).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
fn recovery_rejects_invalid_password_missing_owner_and_non_admin_without_changes() {
    let fixture = Fixture::new(false);
    let mut conn = fixture.conn();
    let original: String = conn
        .query_row("SELECT password_hash FROM auth_accounts", [], |r| r.get(0))
        .unwrap();
    for password in ["short", "            ", &"x".repeat(1025)] {
        assert!(recover_admin(&mut conn, "legacy", password).is_err());
    }
    assert!(recover_admin(&mut conn, "wrong", "valid temporary password").is_err());
    conn.execute("UPDATE auth_accounts SET is_admin=0", [])
        .unwrap();
    assert!(recover_admin(&mut conn, "legacy", "valid temporary password").is_err());
    assert_eq!(
        conn.query_row("SELECT password_hash FROM auth_accounts", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        original
    );
}

#[test]
fn failed_session_revocation_rolls_back_the_credential_reset() {
    let fixture = Fixture::new(false);
    let mut conn = fixture.conn();
    insert_session(&conn, "legacy", "test-session-hash").unwrap();
    let original: String = conn
        .query_row("SELECT password_hash FROM auth_accounts", [], |r| r.get(0))
        .unwrap();
    conn.execute_batch(
        "CREATE TRIGGER reject_revocation BEFORE DELETE ON auth_sessions
        BEGIN SELECT RAISE(ABORT, 'fixture revocation failure'); END;",
    )
    .unwrap();
    assert!(recover_admin(&mut conn, "legacy", "valid temporary password").is_err());
    let (hash, must_change): (String, bool) = conn
        .query_row(
            "SELECT password_hash,must_change_password FROM auth_accounts",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(hash, original);
    assert!(!must_change);
    assert_eq!(
        conn.query_row("SELECT count(*) FROM auth_sessions", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn username_rules_match_bootstrap_and_rename() {
    for username in ["a", "Name_123.test-user", &"a".repeat(64)] {
        assert!(valid_username(username), "{username}");
    }
    for username in [
        "",
        " has-space",
        "has space",
        "trailing ",
        "name\n",
        "é",
        "name@example",
        "user/name",
        &"a".repeat(65),
    ] {
        assert!(!valid_username(username), "{username}");
    }
}

#[test]
fn canonical_origin_is_explicit_and_http_is_loopback_only() {
    assert_eq!(
        validate_origin("https://fitness.example.test/", false).unwrap(),
        (ORIGIN.into(), true)
    );
    for origin in [
        "http://fitness.example.test",
        "https://example.test/path",
        "https://user:pass@example.test",
        "https://example.test/?query",
        "https://example.test/#fragment",
    ] {
        assert!(validate_origin(origin, true).is_err(), "{origin}");
    }
    assert!(validate_origin("http://localhost:3001", false).is_err());
    assert_eq!(
        validate_origin("http://localhost:3001", true).unwrap().1,
        false
    );
}

#[test]
fn bootstrap_preserves_existing_owner_and_rejects_wrong_identity() {
    let mut conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('legacy')", [])
        .unwrap();
    conn.execute("INSERT INTO profiles(user_id,formula_sex,birth_date,height_cm,activity_factor) VALUES ('legacy','female','1990-01-01',170,1.4)", []).unwrap();
    let input = Bootstrap {
        username: "username".into(),
        password: PASSWORD.into(),
    };
    assert!(bootstrap_account(&mut conn, "wrong-owner", &input).is_err());
    bootstrap_account(&mut conn, "legacy", &input).unwrap();
    let (owner, hash): (String, String) = conn
        .query_row("SELECT user_id,password_hash FROM auth_accounts", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(owner, "legacy");
    assert!(hash.starts_with("$argon2id$") && !hash.contains(PASSWORD));
    assert!(verify_password(PASSWORD, &hash));
    assert!(!verify_password("incorrect password", &hash));
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM profiles WHERE user_id='legacy'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}

#[test]
fn restart_ignores_bootstrap_secrets_and_never_resets_a_changed_password() {
    let fixture = Fixture::new(false);
    let mut conn = fixture.conn();
    let original: String = conn
        .query_row("SELECT password_hash FROM auth_accounts", [], |r| r.get(0))
        .unwrap();
    ensure_account(&mut conn, "legacy", || {
        panic!("Bootstrap secrets must not be read for an existing account")
    })
    .unwrap();
    let saved: String = conn
        .query_row("SELECT password_hash FROM auth_accounts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(original, saved);
    ensure_account(&mut conn, "unused-bootstrap-id", || {
        panic!("Existing accounts determine ownership, not bootstrap environment")
    })
    .unwrap();
}

#[tokio::test]
async fn non_admin_sessions_cannot_manage_ai_configuration() {
    let fixture = Fixture::new(false);
    let (cookie, _) = fixture.login().await;
    fixture
        .conn()
        .execute("UPDATE auth_accounts SET is_admin=0", [])
        .unwrap();
    for path in ["/api/v1/ai/keys", "/api/v1/ai/logging"] {
        let response = fixture
            .request("GET", path, Some(&cookie), None, serde_json::Value::Null)
            .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(json(response).await["code"], "admin_required");
    }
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
        StatusCode::OK
    );
}

#[tokio::test]
async fn all_data_routes_and_ai_settings_require_authentication() {
    let fixture = Fixture::new(false);
    for path in [
        "/api/v1/diary?date=2026-01-01",
        "/api/v1/weigh-ins",
        "/api/v1/foods/search?q=milk",
        "/api/v1/foods/search/personal?q=milk",
        "/api/v1/foods/search/catalogue?q=milk",
        "/api/v1/ai/keys",
        "/api/v1/data/export",
        "/api/v1/data/export/csv",
        "/api/v1/library",
        "/api/v1/library/database",
        "/api/v1/auth/session",
        "/api/v1/not-a-route",
    ] {
        let response = fixture
            .request("GET", path, None, None, serde_json::Value::Null)
            .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }
    let response = fixture
        .request(
            "POST",
            "/api/v1/data/reset",
            None,
            Some(ORIGIN),
            serde_json::json!({"confirmation":"RESET"}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM weigh_ins", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn temporary_login_can_only_change_password_or_logout() {
    let fixture = Fixture::new(true);
    let (cookie, account) = fixture.login().await;
    assert_eq!(account["user_id"], "legacy");
    assert_eq!(account["is_admin"], true);
    assert_eq!(account["must_change_password"], true);
    assert!(account.get("password_hash").is_none() && account.get("token_hash").is_none());
    let response = fixture
        .request(
            "GET",
            "/api/v1/weigh-ins",
            Some(&cookie),
            None,
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(response).await["code"], "password_change_required");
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
        StatusCode::OK
    );
    let response = fixture.request("POST", "/api/v1/auth/password", Some(&cookie), Some(ORIGIN),
        serde_json::json!({"current_password":PASSWORD,"new_password":"a new secure test password"})).await;
    assert_eq!(response.status(), StatusCode::OK);
    let fresh_cookie = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(json(response).await["must_change_password"], false);
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/weigh-ins",
                Some(&fresh_cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::OK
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
}

#[tokio::test]
async fn wrong_credentials_are_generic_and_login_is_rate_limited() {
    let fixture = Fixture::new(false);
    for (username, password) in [("username", "wrong"), ("not-a-user", PASSWORD)] {
        let response = fixture
            .request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(ORIGIN),
                serde_json::json!({"username":username,"password":password}),
            )
            .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(json(response).await["code"], "invalid_credentials");
    }
    fixture
        .state
        .attempts
        .lock()
        .unwrap()
        .extend(std::iter::repeat_n(Instant::now(), 10));
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(ORIGIN),
                serde_json::json!({"username":"username","password":PASSWORD})
            )
            .await
            .status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM auth_sessions", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn missing_or_forged_origin_rejects_login_and_authenticated_mutations() {
    let fixture = Fixture::new(false);
    for origin in [None, Some("https://evil.example.test"), Some("null")] {
        assert_eq!(
            fixture
                .request(
                    "POST",
                    "/api/v1/auth/login",
                    None,
                    origin,
                    serde_json::json!({"username":"username","password":PASSWORD})
                )
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let (cookie, _) = fixture.login().await;
    for origin in [None, Some("https://evil.example.test")] {
        assert_eq!(
            fixture
                .request(
                    "POST",
                    "/api/v1/data/reset",
                    Some(&cookie),
                    origin,
                    serde_json::json!({"confirmation":"RESET"})
                )
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM weigh_ins", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn sessions_survive_reopen_but_expire_and_logout_revokes() {
    let fixture = Fixture::new(false);
    let (cookie, _) = fixture.login().await;
    let stored: String = fixture
        .conn()
        .query_row("SELECT token_hash FROM auth_sessions", [], |r| r.get(0))
        .unwrap();
    assert!(!cookie.contains(&stored));
    let restarted = protect(
        crate::application::app(fixture.state.app.clone()),
        fixture.state.clone(),
    );
    assert_eq!(
        restarted
            .oneshot(
                HttpRequest::builder()
                    .uri("/api/v1/auth/session")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/logout",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(
        response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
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
    let (cookie, _) = fixture.login().await;
    fixture
        .conn()
        .execute("UPDATE auth_sessions SET expires_at=0", [])
        .unwrap();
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
}

#[tokio::test]
async fn password_change_reauthenticates_rotates_and_revokes_all_other_sessions() {
    let fixture = Fixture::new(false);
    let (first, _) = fixture.login().await;
    let (second, _) = fixture.login().await;
    for (current, new, status) in [
        (
            "wrong",
            "new password long enough",
            StatusCode::UNAUTHORIZED,
        ),
        (PASSWORD, "short", StatusCode::BAD_REQUEST),
        (PASSWORD, PASSWORD, StatusCode::BAD_REQUEST),
    ] {
        let response = fixture
            .request(
                "POST",
                "/api/v1/auth/password",
                Some(&first),
                Some(ORIGIN),
                serde_json::json!({"current_password":current,"new_password":new}),
            )
            .await;
        assert_eq!(response.status(), status);
        assert!(response.headers().get(header::SET_COOKIE).is_none());
    }
    let response = fixture.request("POST", "/api/v1/auth/password", Some(&first), Some(ORIGIN), serde_json::json!({"current_password":PASSWORD,"new_password":"new password long enough"})).await;
    assert_eq!(response.status(), StatusCode::OK);
    for cookie in [&first, &second] {
        assert_eq!(
            fixture
                .request(
                    "GET",
                    "/api/v1/auth/session",
                    Some(cookie),
                    None,
                    serde_json::Value::Null
                )
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(ORIGIN),
                serde_json::json!({"username":"username","password":PASSWORD})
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
                serde_json::json!({"username":"USERNAME","password":"new password long enough"})
            )
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM auth_sessions", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[tokio::test]
async fn username_change_preserves_owner_password_data_and_existing_sessions() {
    let fixture = Fixture::new(false);
    let (first, _) = fixture.login().await;
    let (second, _) = fixture.login().await;
    let before = json(
        fixture
            .request(
                "GET",
                "/api/v1/data/export",
                Some(&first),
                None,
                serde_json::Value::Null,
            )
            .await,
    )
    .await;
    let hash_before: String = fixture
        .conn()
        .query_row("SELECT password_hash FROM auth_accounts", [], |r| r.get(0))
        .unwrap();
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/username",
            Some(&first),
            Some(ORIGIN),
            serde_json::json!({"current_password":PASSWORD,"new_username":"New.name-123"}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(header::SET_COOKIE).is_none());
    let renamed = json(response).await;
    assert_eq!(renamed["username"], "New.name-123");
    assert_eq!(renamed["user_id"], "legacy");
    assert_eq!(renamed["is_admin"], true);
    assert_eq!(renamed["must_change_password"], false);
    assert!(renamed.get("token_hash").is_none());
    for cookie in [&first, &second] {
        let current = json(
            fixture
                .request(
                    "GET",
                    "/api/v1/auth/session",
                    Some(cookie),
                    None,
                    serde_json::Value::Null,
                )
                .await,
        )
        .await;
        assert_eq!(current["username"], "New.name-123");
    }
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT password_hash FROM auth_accounts", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        hash_before
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM auth_sessions", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
    let after = json(
        fixture
            .request(
                "GET",
                "/api/v1/data/export",
                Some(&first),
                None,
                serde_json::Value::Null,
            )
            .await,
    )
    .await;
    assert_eq!(before, after);
    let mut conn = fixture.conn();
    ensure_account(&mut conn, "legacy", || {
        panic!("Restart must not restore the bootstrap username")
    })
    .unwrap();
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(ORIGIN),
                serde_json::json!({"username":"username","password":PASSWORD})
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
                serde_json::json!({"username":"new.NAME-123","password":PASSWORD})
            )
            .await
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn username_change_validates_and_reauthenticates_without_partial_changes() {
    let fixture = Fixture::new(false);
    let (cookie, _) = fixture.login().await;
    for name in ["", "a name", "é", &"a".repeat(65)] {
        let response = fixture
            .request(
                "POST",
                "/api/v1/auth/username",
                Some(&cookie),
                Some(ORIGIN),
                serde_json::json!({"current_password":PASSWORD,"new_username":name}),
            )
            .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(json(response).await["code"], "invalid_username");
    }
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/username",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::json!({"current_password":"incorrect","new_username":"new-name"}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json(response).await["code"], "invalid_credentials");
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT username FROM auth_accounts", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "username"
    );
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT count(*) FROM auth_sessions", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn username_change_requires_session_origin_and_completed_password_setup() {
    let fixture = Fixture::new(false);
    let body = serde_json::json!({"current_password":PASSWORD,"new_username":"new-name"});
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/auth/username",
                None,
                Some(ORIGIN),
                body.clone()
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let (cookie, _) = fixture.login().await;
    for origin in [None, Some("https://evil.example.test")] {
        assert_eq!(
            fixture
                .request(
                    "POST",
                    "/api/v1/auth/username",
                    Some(&cookie),
                    origin,
                    body.clone()
                )
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    fixture
        .conn()
        .execute("UPDATE auth_accounts SET must_change_password=1", [])
        .unwrap();
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/username",
            Some(&cookie),
            Some(ORIGIN),
            body,
        )
        .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(response).await["code"], "password_change_required");
    assert_eq!(
        fixture
            .conn()
            .query_row("SELECT username FROM auth_accounts", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "username"
    );
}

#[tokio::test]
async fn username_change_handles_case_insensitive_collisions_and_case_only_renames() {
    let fixture = Fixture::new(false);
    let (cookie, _) = fixture.login().await;
    let mut conn = fixture.conn();
    conn.execute("INSERT INTO users(id) VALUES ('other')", [])
        .unwrap();
    bootstrap_account(
        &mut conn,
        "other",
        &Bootstrap {
            username: "taken".into(),
            password: PASSWORD.into(),
        },
    )
    .unwrap();
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/username",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::json!({"current_password":PASSWORD,"new_username":"TAKEN"}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(json(response).await["code"], "username_taken");
    assert_eq!(
        conn.query_row(
            "SELECT username FROM auth_accounts WHERE user_id='legacy'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "username"
    );
    let response = fixture
        .request(
            "POST",
            "/api/v1/auth/username",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::json!({"current_password":PASSWORD,"new_username":"USERNAME"}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["username"], "USERNAME");
}

#[tokio::test]
async fn disabled_accounts_are_rejected_and_other_sessions_get_their_own_data() {
    let fixture = Fixture::new(false);
    let (cookie, _) = fixture.login().await;
    fixture
        .conn()
        .execute("UPDATE auth_accounts SET disabled=1", [])
        .unwrap();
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
    let mut conn = fixture.conn();
    conn.execute("INSERT INTO users(id) VALUES ('other')", [])
        .unwrap();
    bootstrap_account(
        &mut conn,
        "other",
        &Bootstrap {
            username: "other".into(),
            password: PASSWORD.into(),
        },
    )
    .unwrap();
    let other_token = token();
    insert_session(&conn, "other", &token_hash(&other_token)).unwrap();
    conn.execute(
        "UPDATE auth_accounts SET must_change_password=0 WHERE user_id='other'",
        [],
    )
    .unwrap();
    let response = fixture
        .request(
            "GET",
            "/api/v1/weigh-ins",
            Some(&format!("__Host-tracker_session={other_token}")),
            None,
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await, serde_json::json!([]));
}

#[tokio::test]
async fn user_exports_and_reset_do_not_include_or_destroy_authentication() {
    let fixture = Fixture::new(false);
    let (cookie, _) = fixture.login().await;
    let response = fixture
        .request(
            "GET",
            "/api/v1/data/export",
            Some(&cookie),
            None,
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let backup = json(response).await;
    assert!(backup["tables"].get("auth_accounts").is_none());
    assert!(backup["tables"].get("auth_sessions").is_none());
    assert!(!backup.to_string().contains("password_hash"));
    let response = fixture
        .request(
            "POST",
            "/api/v1/data/reset",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::json!({"confirmation":"RESET"}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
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
        StatusCode::OK
    );
}

#[cfg(feature = "web")]
#[tokio::test]
async fn embedded_frontend_serves_the_login_shell_but_not_private_api_data() {
    let fixture = Fixture::new(false);
    for path in ["/", "/diary", "/settings/user"] {
        let response = fixture
            .router
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .contains("text/html")
        );
        let body = String::from_utf8(
            to_bytes(response.into_body(), 1_000_000)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        // adapter-static emits a client-only shell; AuthGate mounts in JS.
        assert!(body.contains("/_app/immutable/entry/") && body.contains("kit.start"));
        assert!(!body.contains("old-weight"));
    }
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/weigh-ins",
                None,
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[test]
fn cookie_parser_rejects_ambiguous_and_malformed_tokens() {
    let token = token();
    let mut headers = HeaderMap::new();
    headers.insert(
        header::COOKIE,
        format!("unrelated=x; __Host-tracker_session={token}")
            .parse()
            .unwrap(),
    );
    assert_eq!(
        session_token(&headers, "__Host-tracker_session"),
        Some(token.clone())
    );
    headers.append(
        header::COOKIE,
        format!("__Host-tracker_session={token}").parse().unwrap(),
    );
    assert!(session_token(&headers, "__Host-tracker_session").is_none());
    headers.insert(
        header::COOKIE,
        "__Host-tracker_session=short".parse().unwrap(),
    );
    assert!(session_token(&headers, "__Host-tracker_session").is_none());
}

#[tokio::test]
async fn classifier_uses_verified_owner_instead_of_router_owner() {
    let fixture = Fixture::new(false);
    let conn = fixture.conn();
    conn.execute("INSERT INTO users(id) VALUES ('classifier-owner')", [])
        .unwrap();
    conn.execute("INSERT INTO auth_accounts(user_id,username,password_hash,must_change_password) VALUES ('classifier-owner','classifier-owner',?1,0)", [hash_password(PASSWORD).unwrap()]).unwrap();
    conn.execute("INSERT INTO foods(id,user_id,source,name) VALUES ('classifier-food','classifier-owner','custom','Food')", []).unwrap();
    drop(conn);
    let login = fixture
        .request(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(ORIGIN),
            serde_json::json!({"username":"classifier-owner","password":PASSWORD}),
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
    let response = fixture
        .request(
            "POST",
            "/api/v1/foods/classify",
            Some(&cookie),
            Some(ORIGIN),
            serde_json::json!({"query":"Food","ids":["classifier-food"]}),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["status"], "disabled");
    let (bootstrap_cookie, _) = fixture.login().await;
    let foreign = fixture
        .request(
            "POST",
            "/api/v1/foods/classify",
            Some(&bootstrap_cookie),
            Some(ORIGIN),
            serde_json::json!({"query":"Food","ids":["classifier-food"]}),
        )
        .await;
    assert_eq!(foreign.status(), StatusCode::BAD_REQUEST);
}
