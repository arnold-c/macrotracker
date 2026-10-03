//! Password authentication with session-scoped personal data ownership.
//! Security state is deliberately excluded from ordinary user backup/restore.
use crate::request_context::with_db;
mod accounts;

use crate::{AppState, Owner};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::{
    Extension, Json, Router,
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use tracker_db::rusqlite::{OptionalExtension, params};

const SESSION_SECONDS: i64 = 30 * 24 * 60 * 60;
const MAX_PASSWORD_BYTES: usize = 1024;
const USERNAME_REQUIREMENTS: &str =
    "Username must be 1–64 ASCII letters, numbers, dots, underscores or hyphens";

#[derive(Clone)]
pub struct AuthState {
    app: AppState,
    origin: Arc<str>,
    secure: bool,
    dummy_hash: Arc<str>,
    attempts: Arc<Mutex<VecDeque<Instant>>>,
    hashing: Arc<Semaphore>,
}

#[derive(Clone, Serialize)]
struct Session {
    #[serde(skip)]
    token_hash: String,
    user_id: String,
    username: String,
    is_admin: bool,
    must_change_password: bool,
}

#[derive(Debug)]
struct AuthError(StatusCode, &'static str, &'static str);
impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        (
            self.0,
            Json(serde_json::json!({"code": self.1, "message": self.2})),
        )
            .into_response()
    }
}
fn unauthorized() -> AuthError {
    AuthError(
        StatusCode::UNAUTHORIZED,
        "unauthenticated",
        "Please sign in.",
    )
}
fn invalid_credentials() -> AuthError {
    AuthError(
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
        "Incorrect username or password.",
    )
}
fn server_error(_: impl std::fmt::Display) -> AuthError {
    AuthError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "auth_unavailable",
        "Authentication is unavailable. Try again.",
    )
}
fn rate_limited() -> AuthError {
    AuthError(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        "Too many attempts. Wait a minute and try again.",
    )
}
fn valid_username(username: &str) -> bool {
    !username.is_empty()
        && username.len() <= 64
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
fn valid_password(password: &str) -> bool {
    password.chars().count() >= 12
        && password.len() <= MAX_PASSWORD_BYTES
        && !password.trim().is_empty()
}
fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| "Could not hash password".into())
}
fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).ok().is_some_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}
fn token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}
fn token_hash(token: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}

struct Bootstrap {
    username: String,
    password: String,
}

/// Bootstrap once, never overwrite an existing password on restart.
/// TRACKER_USER_ID identifies the legacy owner only during first bootstrap.
pub fn initialize(
    app: AppState,
    bootstrap_id: &str,
) -> Result<AuthState, Box<dyn std::error::Error>> {
    let origin = std::env::var("TRACKER_AUTH_ORIGIN")
        .map_err(|_| "Set TRACKER_AUTH_ORIGIN to the app's canonical HTTPS origin (e.g. https://fitness.example.com)")?;
    let allow_http = std::env::var("TRACKER_AUTH_ALLOW_HTTP").as_deref() == Ok("true");
    let (origin, secure) = validate_origin(&origin, allow_http)?;
    let mut conn = tracker_db::open_existing(&app.database)?;
    ensure_account(&mut conn, bootstrap_id, || {
        Ok(Bootstrap {
        username: std::env::var("TRACKER_BOOTSTRAP_USERNAME")
            .map_err(|_| "No account exists. Supply TRACKER_BOOTSTRAP_USERNAME and TRACKER_BOOTSTRAP_PASSWORD for the first launch")?,
        password: std::env::var("TRACKER_BOOTSTRAP_PASSWORD")
            .map_err(|_| "No account exists. Supply TRACKER_BOOTSTRAP_USERNAME and TRACKER_BOOTSTRAP_PASSWORD for the first launch")?,
    })
    })?;
    // Unknown usernames still perform password verification to avoid a fast
    // account-existence signal. Hashing concurrency and attempts are bounded.
    Ok(AuthState {
        app,
        origin: origin.into(),
        secure,
        dummy_hash: hash_password(&token())?.into(),
        attempts: Default::default(),
        hashing: Arc::new(Semaphore::new(1)),
    })
}

fn validate_origin(origin: &str, allow_http: bool) -> Result<(String, bool), &'static str> {
    let url = reqwest::Url::parse(origin).map_err(|_| "Invalid TRACKER_AUTH_ORIGIN")?;
    let secure = url.scheme() == "https";
    let local_http = allow_http
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (!secure && !local_http)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host_str().is_none()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "TRACKER_AUTH_ORIGIN must be an HTTPS origin without a path; HTTP is opt-in and loopback-only",
        );
    }
    Ok((url.origin().ascii_serialization(), secure))
}

fn ensure_account(
    conn: &mut tracker_db::rusqlite::Connection,
    user_id: &str,
    bootstrap: impl FnOnce() -> Result<Bootstrap, String>,
) -> Result<(), String> {
    let account_count: i64 = conn
        .query_row("SELECT count(*) FROM auth_accounts", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if account_count > 0 {
        let administrator: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM auth_accounts WHERE is_admin=1 AND disabled=0)",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        return if administrator {
            Ok(())
        } else {
            Err("No enabled administrator exists. Use the local recover-admin command".into())
        };
    }
    bootstrap_account(conn, user_id, &bootstrap()?)
}

fn bootstrap_account(
    conn: &mut tracker_db::rusqlite::Connection,
    user_id: &str,
    input: &Bootstrap,
) -> Result<(), String> {
    if !valid_username(&input.username) {
        return Err(USERNAME_REQUIREMENTS.into());
    }
    if !valid_password(&input.password) {
        return Err(
            "Bootstrap password must contain at least 12 characters and at most 1024 bytes".into(),
        );
    }
    let hash = hash_password(&input.password)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let known: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id=?1)",
            [user_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let users: i64 = tx
        .query_row("SELECT count(*) FROM users", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if !known && users > 0 {
        return Err("Configured TRACKER_USER_ID does not exist. Set it to the existing data owner's ID; no records were reassigned".into());
    }
    tx.execute("INSERT OR IGNORE INTO users(id) VALUES (?1)", [user_id])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO auth_accounts(user_id,username,password_hash,is_admin) VALUES (?1,?2,?3,1)",
        params![user_id, input.username, hash],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

/// Host-local recovery: never creates an account or changes data ownership.
/// Disabled administrators may be recovered, but ordinary accounts cannot be
/// promoted through this operation. Session revocation and reset are atomic.
pub(super) fn recover_admin(
    conn: &mut tracker_db::rusqlite::Connection,
    user_id: &str,
    password: &str,
) -> Result<String, String> {
    if !valid_password(password) {
        return Err("Temporary password must contain at least 12 characters, at most 1024 bytes, and not be all whitespace".into());
    }
    let hash = hash_password(password)?;
    let tx = conn
        .transaction_with_behavior(tracker_db::rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let username: String = tx
        .query_row(
            "SELECT username FROM auth_accounts WHERE user_id=?1 AND is_admin=1",
            [user_id],
            |row| row.get(0),
        )
        .map_err(|_| "No administrator account exists for this user ID")?;
    tx.execute(
        "UPDATE auth_accounts SET password_hash=?1,must_change_password=1,disabled=0,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE user_id=?2",
        params![hash, user_id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM auth_sessions WHERE user_id=?1", [user_id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(username)
}

/// The data router is private by default, including imports, AI and unknown API
/// paths. Static assets contain no user data and can serve the sign-in shell.
pub fn protect(router: Router, state: AuthState) -> Router {
    let auth = Router::new()
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/session", get(current))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/password", post(change_password))
        .route("/api/v1/auth/username", post(change_username))
        .merge(accounts::route())
        // Two 1024-byte passwords can expand sixfold when JSON-escaped.
        .layer(axum::extract::DefaultBodyLimit::max(16_384))
        .with_state(state.clone());
    router
        .merge(auth)
        .layer(middleware::from_fn_with_state(state, guard))
}

impl AuthState {
    fn cookie_name(&self) -> &'static str {
        if self.secure {
            "__Host-tracker_session"
        } else {
            "tracker_session"
        }
    }
    fn cookie(&self, value: &str, max_age: i64) -> String {
        format!(
            "{}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{}",
            self.cookie_name(),
            if self.secure { "; Secure" } else { "" }
        )
    }
    fn permit_attempt(&self) -> Result<tokio::sync::OwnedSemaphorePermit, AuthError> {
        let mut attempts = self.attempts.lock().map_err(server_error)?;
        let now = Instant::now();
        while attempts
            .front()
            .is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(60))
        {
            attempts.pop_front();
        }
        if attempts.len() >= 10 {
            return Err(rate_limited());
        }
        let permit = self
            .hashing
            .clone()
            .try_acquire_owned()
            .map_err(|_| rate_limited())?;
        attempts.push_back(now);
        Ok(permit)
    }
    fn check_origin(&self, headers: &HeaderMap) -> Result<(), AuthError> {
        if headers.get_all(header::ORIGIN).iter().count() != 1
            || headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
                != Some(self.origin.as_ref())
        {
            return Err(AuthError(
                StatusCode::FORBIDDEN,
                "invalid_origin",
                "Request must come from this app's configured origin.",
            ));
        }
        Ok(())
    }
}

fn session_token(headers: &HeaderMap, name: &str) -> Option<String> {
    let mut found = None;
    for header in headers.get_all(header::COOKIE) {
        for cookie in header.to_str().ok()?.split(';') {
            let Some((key, value)) = cookie.trim().split_once('=') else {
                continue;
            };
            if key == name {
                if found.is_some()
                    || value.len() != 43
                    || !value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    return None;
                }
                found = Some(value.to_owned());
            }
        }
    }
    found
}

async fn session(state: &AuthState, headers: &HeaderMap) -> Result<Session, AuthError> {
    let hash = session_token(headers, state.cookie_name())
        .map(|token| token_hash(&token))
        .ok_or_else(unauthorized)?;
    with_db(state.app.clone(), move |conn| {
        conn.query_row(
            "SELECT a.user_id,a.username,a.is_admin,a.must_change_password FROM auth_sessions s
         JOIN auth_accounts a ON a.user_id=s.user_id
         WHERE s.token_hash=?1 AND s.expires_at>?2 AND a.disabled=0",
            params![hash, chrono::Utc::now().timestamp()],
            |row| {
                Ok(Session {
                    token_hash: hash.clone(),
                    user_id: row.get(0)?,
                    username: row.get(1)?,
                    is_admin: row.get(2)?,
                    must_change_password: row.get(3)?,
                })
            },
        )
        .optional()
    })
    .await
    .map_err(server_error)?
    .ok_or_else(unauthorized)
}

async fn guard(State(state): State<AuthState>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    if path == "/api" || path.starts_with("/api/") {
        let result = async {
            if !matches!(
                *request.method(),
                Method::GET | Method::HEAD | Method::OPTIONS
            ) {
                state.check_origin(request.headers())?;
            }
            if path != "/api/v1/auth/login" {
                let session = session(&state, request.headers()).await?;
                if (path.starts_with("/api/v1/ai/")
                    || path.starts_with("/api/v1/admin/")
                    || path.starts_with("/api/v1/data/restore"))
                    && !session.is_admin
                {
                    return Err(AuthError(
                        StatusCode::FORBIDDEN,
                        "admin_required",
                        "Administrator access required.",
                    ));
                }
                if session.must_change_password
                    && !matches!(
                        path.as_str(),
                        "/api/v1/auth/session" | "/api/v1/auth/password" | "/api/v1/auth/logout"
                    )
                {
                    return Err(AuthError(
                        StatusCode::FORBIDDEN,
                        "password_change_required",
                        "Change your temporary password before continuing.",
                    ));
                }
                let owner = Owner {
                    database: state.app.database.clone(),
                    user_id: session.user_id.clone().into(),
                };
                request.extensions_mut().insert(owner);
                request.extensions_mut().insert(session);
            }
            Ok::<_, AuthError>(())
        }
        .await;
        let mut response = match result {
            Ok(()) => {
                let user = request
                    .extensions()
                    .get::<Session>()
                    .map(|session| session.user_id.clone());
                match user {
                    Some(user) => crate::ai_debug::USER.scope(user, next.run(request)).await,
                    None => next.run(request).await,
                }
            }
            Err(error) => error.into_response(),
        };
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
        response
            .headers_mut()
            .insert(header::VARY, "Cookie".parse().unwrap());
        return response;
    }
    next.run(request).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    username: String,
    password: String,
}

async fn login(
    State(state): State<AuthState>,
    Json(input): Json<Login>,
) -> Result<Response, AuthError> {
    if input.username.len() > 64 || input.password.len() > MAX_PASSWORD_BYTES {
        return Err(invalid_credentials());
    }
    let permit = state.permit_attempt()?;
    let dummy = state.dummy_hash.clone();
    let new_token = token();
    let hash = token_hash(&new_token);
    let result = with_db(state.app.clone(), move |conn| {
        let _permit = permit;
        let account: Option<(String, String)> = conn.query_row(
            "SELECT password_hash,user_id FROM auth_accounts WHERE username=?1 COLLATE NOCASE AND disabled=0",
            params![input.username], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
        let password_hash = account.as_ref().map(|a| a.0.as_str()).unwrap_or(&dummy);
        let verified = verify_password(&input.password, password_hash);
        let Some((password_hash, owner)) = account.filter(|_| verified) else { return Ok(None); };
        // Recheck under the transaction: password changes racing a login must
        // not leave a session authenticated using the superseded password.
        let tx = conn.transaction()?;
        let account = tx.query_row(
            "SELECT user_id,username,is_admin,must_change_password FROM auth_accounts WHERE user_id=?1 AND password_hash=?2 AND username=?3 COLLATE NOCASE AND disabled=0",
            params![owner, password_hash, input.username], |row| Ok(Session { token_hash: hash.clone(),
                user_id: row.get(0)?, username: row.get(1)?, is_admin: row.get(2)?, must_change_password: row.get(3)? })).optional()?;
        if let Some(ref account) = account { insert_session(&tx, &account.user_id, &hash)?; }
        tx.commit()?;
        Ok(account)
    }).await.map_err(server_error)?.ok_or_else(invalid_credentials)?;
    Ok(with_cookie(
        Json(result).into_response(),
        &state.cookie(&new_token, SESSION_SECONDS),
    ))
}

fn insert_session(
    conn: &tracker_db::rusqlite::Connection,
    user: &str,
    hash: &str,
) -> tracker_db::rusqlite::Result<()> {
    let now = chrono::Utc::now().timestamp();
    conn.execute("DELETE FROM auth_sessions WHERE expires_at<=?1", [now])?;
    conn.execute(
        "INSERT INTO auth_sessions(token_hash,user_id,created_at,expires_at) VALUES (?1,?2,?3,?4)",
        params![hash, user, now, now + SESSION_SECONDS],
    )?;
    Ok(())
}
fn with_cookie(mut response: Response, cookie: &str) -> Response {
    response.headers_mut().insert(
        header::SET_COOKIE,
        cookie.parse().expect("Generated cookie uses ASCII"),
    );
    response
}
async fn current(Extension(session): Extension<Session>) -> Json<Session> {
    Json(session)
}

async fn logout(
    State(state): State<AuthState>,
    Extension(session): Extension<Session>,
) -> Result<Response, AuthError> {
    with_db(state.app.clone(), move |conn| {
        conn.execute(
            "DELETE FROM auth_sessions WHERE token_hash=?1",
            [session.token_hash],
        )?;
        Ok(())
    })
    .await
    .map_err(server_error)?;
    Ok(with_cookie(
        StatusCode::NO_CONTENT.into_response(),
        &state.cookie("", 0),
    ))
}

/// Returns the verified hash so a mutation can recheck it under its transaction.
fn verified_account_password(
    conn: &tracker_db::rusqlite::Connection,
    user_id: &str,
    password: &str,
) -> tracker_db::rusqlite::Result<Option<String>> {
    let hash: Option<String> = conn
        .query_row(
            "SELECT password_hash FROM auth_accounts WHERE user_id=?1 AND disabled=0",
            [user_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(hash.filter(|hash| verify_password(password, hash)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordChange {
    current_password: String,
    new_password: String,
}
async fn change_password(
    State(state): State<AuthState>,
    Extension(mut session): Extension<Session>,
    Json(input): Json<PasswordChange>,
) -> Result<Response, AuthError> {
    if !valid_password(&input.new_password) || input.current_password.len() > MAX_PASSWORD_BYTES {
        return Err(AuthError(
            StatusCode::BAD_REQUEST,
            "invalid_password",
            "New password must contain at least 12 characters and at most 1024 bytes.",
        ));
    }
    if input.current_password == input.new_password {
        return Err(AuthError(
            StatusCode::BAD_REQUEST,
            "unchanged_password",
            "Choose a different password.",
        ));
    }
    let permit = state.permit_attempt()?;
    let owner = session.user_id.clone();
    let old_token_hash = session.token_hash.clone();
    let new_token = token();
    let new_token_hash = token_hash(&new_token);
    let hash_for_db = new_token_hash.clone();
    let changed = with_db(state.app.clone(), move |conn| {
        let _permit = permit;
        let Some(current_hash) = verified_account_password(conn, &owner, &input.current_password)? else { return Ok(false); };
        let new_hash = hash_password(&input.new_password).map_err(tracker_db::rusqlite::Error::InvalidParameterName)?;
        let tx = conn.transaction()?;
        let now = chrono::Utc::now().timestamp();
        let changed = tx.execute("UPDATE auth_accounts SET password_hash=?1,must_change_password=0,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
            WHERE user_id=?2 AND password_hash=?3 AND disabled=0
              AND EXISTS(SELECT 1 FROM auth_sessions WHERE token_hash=?4 AND user_id=?2 AND expires_at>?5)",
            params![new_hash, owner, current_hash, old_token_hash, now])? == 1;
        if changed {
            tx.execute("DELETE FROM auth_sessions WHERE user_id=?1", [&owner])?;
            insert_session(&tx, &owner, &hash_for_db)?;
        }
        tx.commit()?;
        Ok(changed)
    }).await.map_err(server_error)?;
    if !changed {
        return Err(invalid_credentials());
    }
    session.must_change_password = false;
    session.token_hash = new_token_hash;
    Ok(with_cookie(
        Json(session).into_response(),
        &state.cookie(&new_token, SESSION_SECONDS),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsernameChange {
    current_password: String,
    new_username: String,
}
enum UsernameChangeResult {
    Changed,
    NotVerified,
    Taken,
}

async fn change_username(
    State(state): State<AuthState>,
    Extension(mut session): Extension<Session>,
    Json(input): Json<UsernameChange>,
) -> Result<Json<Session>, AuthError> {
    if !valid_username(&input.new_username) {
        return Err(AuthError(
            StatusCode::BAD_REQUEST,
            "invalid_username",
            USERNAME_REQUIREMENTS,
        ));
    }
    if input.current_password.len() > MAX_PASSWORD_BYTES {
        return Err(invalid_credentials());
    }
    let permit = state.permit_attempt()?;
    let owner = session.user_id.clone();
    let session_hash = session.token_hash.clone();
    let username = input.new_username.clone();
    let result = with_db(state.app.clone(), move |conn| {
        let _permit = permit;
        let Some(password_hash) = verified_account_password(conn, &owner, &input.current_password)? else {
            return Ok(UsernameChangeResult::NotVerified);
        };
        let tx = conn.transaction()?;
        // Only rename the credential: stable IDs, password, role and existing
        // sessions remain unchanged. Recheck proof/session after verification.
        let changed = match tx.execute("UPDATE auth_accounts SET username=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
            WHERE user_id=?2 AND password_hash=?3 AND disabled=0
              AND EXISTS(SELECT 1 FROM auth_sessions WHERE token_hash=?4 AND user_id=?2 AND expires_at>?5)",
            params![input.new_username, owner, password_hash, session_hash, chrono::Utc::now().timestamp()]) {
            Ok(rows) => rows == 1,
            Err(tracker_db::rusqlite::Error::SqliteFailure(error, _))
                if error.extended_code == tracker_db::rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE => {
                    return Ok(UsernameChangeResult::Taken);
                }
            Err(error) => return Err(error),
        };
        tx.commit()?;
        Ok(if changed { UsernameChangeResult::Changed } else { UsernameChangeResult::NotVerified })
    }).await.map_err(server_error)?;
    match result {
        UsernameChangeResult::Changed => {
            session.username = username;
            Ok(Json(session))
        }
        UsernameChangeResult::NotVerified => Err(invalid_credentials()),
        UsernameChangeResult::Taken => Err(AuthError(
            StatusCode::CONFLICT,
            "username_taken",
            "That username is already in use.",
        )),
    }
}

#[cfg(test)]
mod tests;
