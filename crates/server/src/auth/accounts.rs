//! Administrator-controlled provisioning and credential/role lifecycle.
//! Every mutation rechecks the actor's password, live session and role under
//! the same SQLite write transaction. No registration or client-chosen IDs.
use super::{
    AuthError, AuthState, MAX_PASSWORD_BYTES, Session, USERNAME_REQUIREMENTS, hash_password,
    invalid_credentials, server_error, valid_password, valid_username, verified_account_password,
};
use crate::request_context::with_db;
use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracker_db::rusqlite::{Connection, Transaction, TransactionBehavior, params};

impl From<tracker_db::rusqlite::Error> for AuthError {
    fn from(error: tracker_db::rusqlite::Error) -> Self {
        server_error(error)
    }
}
fn invalid(message: &'static str) -> AuthError {
    AuthError(StatusCode::BAD_REQUEST, "invalid_account", message)
}
fn conflict(code: &'static str, message: &'static str) -> AuthError {
    AuthError(StatusCode::CONFLICT, code, message)
}

#[derive(Serialize)]
struct Account {
    user_id: String,
    username: String,
    is_admin: bool,
    disabled: bool,
    must_change_password: bool,
}
fn list(conn: &Connection) -> tracker_db::rusqlite::Result<Vec<Account>> {
    conn.prepare("SELECT user_id,username,is_admin,disabled,must_change_password FROM auth_accounts ORDER BY username COLLATE NOCASE")?
        .query_map([], |r| Ok(Account { user_id:r.get(0)?, username:r.get(1)?, is_admin:r.get(2)?, disabled:r.get(3)?, must_change_password:r.get(4)? }))?.collect()
}
async fn accounts(State(state): State<AuthState>) -> Result<Json<Vec<Account>>, AuthError> {
    with_db(state.app, |conn| list(conn))
        .await
        .map(Json)
        .map_err(server_error)
}

fn enabled_administrators(tx: &Transaction<'_>) -> tracker_db::rusqlite::Result<i64> {
    tx.query_row(
        "SELECT count(*) FROM auth_accounts WHERE is_admin=1 AND disabled=0",
        [],
        |row| row.get(0),
    )
}
fn last_administrator() -> AuthError {
    conflict(
        "last_admin",
        "Cannot demote, disable or delete access to the last enabled administrator.",
    )
}
fn require_other_account(tx: &Transaction<'_>, actor: &str, target: &str) -> Result<(), AuthError> {
    if actor != target {
        return Ok(());
    }
    if enabled_administrators(tx)? == 1 {
        return Err(last_administrator());
    }
    Err(conflict(
        "current_account",
        "Cannot disable or delete access to the account you are signed in to.",
    ))
}

pub(super) async fn mutate<T: Send + 'static, E>(
    state: AuthState,
    actor: Session,
    password: String,
    action: impl FnOnce(&Transaction<'_>) -> Result<T, E> + Send + 'static,
) -> Result<T, E>
where
    E: From<AuthError> + From<tracker_db::rusqlite::Error> + Send + 'static,
{
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(invalid_credentials().into());
    }
    let permit = state.permit_attempt()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let mut conn = tracker_db::open_existing(&state.app.database)?;
        conn.busy_timeout(Duration::from_secs(30))?;
        let hash = verified_account_password(&conn, &actor.user_id, &password)?.ok_or_else(invalid_credentials)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let allowed: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM auth_accounts a JOIN auth_sessions s ON s.user_id=a.user_id
            WHERE a.user_id=?1 AND a.password_hash=?2 AND a.is_admin=1 AND a.disabled=0 AND a.must_change_password=0
            AND s.token_hash=?3 AND s.expires_at>?4)",
            params![actor.user_id,hash,actor.token_hash,chrono::Utc::now().timestamp()], |r| r.get(0))?;
        if !allowed { return Err(AuthError(StatusCode::FORBIDDEN, "admin_required", "Administrator verification required.").into()); }
        let result = action(&tx)?;
        let administrators = enabled_administrators(&tx)?;
        if administrators == 0 {
            return Err(last_administrator().into());
        }
        tx.commit()?;
        Ok(result)
    }).await.map_err(server_error)?
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    current_password: String,
    username: String,
    temporary_password: String,
    #[serde(default)]
    is_admin: bool,
}
async fn create(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Json(input): Json<Create>,
) -> Result<(StatusCode, Json<Account>), AuthError> {
    if !valid_username(&input.username) {
        return Err(invalid(USERNAME_REQUIREMENTS));
    }
    if !valid_password(&input.temporary_password) {
        return Err(invalid(
            "Temporary password must contain 12 characters, at most 1024 bytes, and not be all whitespace.",
        ));
    }
    mutate(state, actor, input.current_password, move |tx| {
        let taken: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM auth_accounts WHERE username=?1 COLLATE NOCASE)", [&input.username], |r| r.get(0))?;
        if taken { return Err(conflict("username_taken", "That username is already in use.")); }
        let user_id = uuid::Uuid::now_v7().to_string();
        let hash = hash_password(&input.temporary_password).map_err(server_error)?;
        tx.execute("INSERT INTO users(id) VALUES (?1)", [&user_id])?;
        tx.execute("INSERT INTO auth_accounts(user_id,username,password_hash,is_admin) VALUES (?1,?2,?3,?4)",
            params![user_id,input.username,hash,input.is_admin])?;
        Ok((StatusCode::CREATED, Json(Account { user_id, username:input.username, is_admin:input.is_admin, disabled:false, must_change_password:true })))
    }).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Role {
    current_password: String,
    is_admin: bool,
}
async fn role(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Path(user): Path<String>,
    Json(input): Json<Role>,
) -> Result<StatusCode, AuthError> {
    mutate(state, actor, input.current_password, move |tx| {
        if tx.execute("UPDATE auth_accounts SET is_admin=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE user_id=?2", params![input.is_admin,user])? != 1 {
            return Err(AuthError(StatusCode::NOT_FOUND, "account_missing", "Account not found."));
        }
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Status {
    current_password: String,
    disabled: bool,
}
async fn status(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Path(user): Path<String>,
    Json(input): Json<Status>,
) -> Result<StatusCode, AuthError> {
    let actor_id = actor.user_id.clone();
    mutate(state, actor, input.current_password, move |tx| {
        if input.disabled { require_other_account(tx, &actor_id, &user)?; }
        if tx.execute("UPDATE auth_accounts SET disabled=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE user_id=?2", params![input.disabled,user])? != 1 {
            return Err(AuthError(StatusCode::NOT_FOUND, "account_missing", "Account not found."));
        }
        if input.disabled { tx.execute("DELETE FROM auth_sessions WHERE user_id=?1", [user])?; }
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reset {
    current_password: String,
    temporary_password: String,
}
async fn reset(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Path(user): Path<String>,
    Json(input): Json<Reset>,
) -> Result<StatusCode, AuthError> {
    if !valid_password(&input.temporary_password) {
        return Err(invalid(
            "Temporary password must contain 12 characters, at most 1024 bytes, and not be all whitespace.",
        ));
    }
    mutate(state, actor, input.current_password, move |tx| {
        let hash = hash_password(&input.temporary_password).map_err(server_error)?;
        if tx.execute("UPDATE auth_accounts SET password_hash=?1,must_change_password=1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE user_id=?2", params![hash,user])? != 1 {
            return Err(AuthError(StatusCode::NOT_FOUND, "account_missing", "Account not found."));
        }
        // Reset does not promote/re-enable a disabled account. Enabling is a
        // separate deliberate operation, with last-admin protection.
        tx.execute("DELETE FROM auth_sessions WHERE user_id=?1", [user])?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Authorize {
    current_password: String,
}

async fn export_account(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Path(user): Path<String>,
    Json(input): Json<Authorize>,
) -> Result<impl IntoResponse, AuthError> {
    let data = mutate(state, actor, input.current_password, move |tx| {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM auth_accounts WHERE user_id=?1)",
            [&user],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(AuthError(
                StatusCode::NOT_FOUND,
                "account_missing",
                "Account not found.",
            ));
        }
        // Already inside the authorization transaction: do not open a nested backup transaction.
        crate::personal_export::backup_tables(tx, &user).map_err(server_error)
    })
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (
                header::CONTENT_DISPOSITION,
                crate::personal_export::export_disposition("fitness-tracker-user-backup.json"),
            ),
        ],
        Json(data),
    ))
}

/// Permanently remove sign-in access, not personal records or shared copies.
async fn delete_access(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Path(user): Path<String>,
    Json(input): Json<Authorize>,
) -> Result<StatusCode, AuthError> {
    let actor_id = actor.user_id.clone();
    mutate(state, actor, input.current_password, move |tx| {
        require_other_account(tx, &actor_id, &user)?;
        tx.execute("DELETE FROM auth_sessions WHERE user_id=?1", [&user])?;
        if tx.execute("DELETE FROM auth_accounts WHERE user_id=?1", [&user])? != 1 {
            return Err(AuthError(
                StatusCode::NOT_FOUND,
                "account_missing",
                "Account not found.",
            ));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recovery {
    current_password: String,
    backup: serde_json::Value,
    #[serde(default)]
    resolutions: crate::restore::Resolutions,
    confirmation: Option<String>,
}

enum RecoveryError {
    Access(AuthError),
    Backup(String),
}
impl From<AuthError> for RecoveryError {
    fn from(error: AuthError) -> Self {
        Self::Access(error)
    }
}
impl From<tracker_db::rusqlite::Error> for RecoveryError {
    fn from(error: tracker_db::rusqlite::Error) -> Self {
        Self::Access(server_error(error))
    }
}
impl IntoResponse for RecoveryError {
    fn into_response(self) -> axum::response::Response {
        match self {
            Self::Access(error) => error.into_response(),
            Self::Backup(message) => (StatusCode::BAD_REQUEST, message).into_response(),
        }
    }
}
fn require_recovery_account(tx: &Transaction<'_>, user: &str) -> Result<(), RecoveryError> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM auth_accounts WHERE user_id=?1)",
        [user],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(AuthError(
            StatusCode::NOT_FOUND,
            "account_missing",
            "Account not found.",
        )
        .into());
    }
    Ok(())
}
async fn preview_recovery(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Path(user): Path<String>,
    Json(input): Json<Recovery>,
) -> Result<Json<crate::restore::Report>, RecoveryError> {
    mutate(state, actor, input.current_password, move |tx| {
        require_recovery_account(tx, &user)?;
        crate::restore::preview_in_transaction(tx, &user, &input.backup)
            .map_err(RecoveryError::Backup)
    })
    .await
    .map(Json)
}
async fn restore_recovery(
    State(state): State<AuthState>,
    Extension(actor): Extension<Session>,
    Path(user): Path<String>,
    Json(input): Json<Recovery>,
) -> Result<Json<serde_json::Value>, RecoveryError> {
    if input.confirmation.as_deref() != Some("RESTORE") {
        return Err(RecoveryError::Backup("Type RESTORE to confirm".into()));
    }
    let report = mutate(state, actor, input.current_password, move |tx| {
        require_recovery_account(tx, &user)?;
        crate::restore::restore_in_transaction(tx, &user, &input.backup, &input.resolutions)
            .map_err(RecoveryError::Backup)
    })
    .await?;
    Ok(Json(
        serde_json::json!({ "rows": report.changed(), "report": report }),
    ))
}

pub(super) fn route() -> Router<AuthState> {
    Router::new()
        .route("/api/v1/admin/accounts", get(accounts).post(create))
        .route("/api/v1/admin/accounts/{id}/role", post(role))
        .route("/api/v1/admin/accounts/{id}/status", post(status))
        .route("/api/v1/admin/accounts/{id}/password", post(reset))
        .route("/api/v1/admin/accounts/{id}/export", post(export_account))
        .route(
            "/api/v1/admin/accounts/{id}/restore/preview",
            post(preview_recovery).layer(axum::extract::DefaultBodyLimit::max(
                crate::restore::MAX_BACKUP,
            )),
        )
        .route(
            "/api/v1/admin/accounts/{id}/restore",
            post(restore_recovery).layer(axum::extract::DefaultBodyLimit::max(
                crate::restore::MAX_BACKUP,
            )),
        )
        .route(
            "/api/v1/admin/accounts/{id}/delete-access",
            post(delete_access),
        )
}
