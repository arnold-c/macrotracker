//! Restore a table-oriented user backup without replacing existing data.

use std::collections::BTreeSet;
use axum::{Json, extract::{DefaultBodyLimit, State}, http::StatusCode, routing::post, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tracker_db::rusqlite::{Connection, Transaction, params_from_iter, types::Value as SqlValue};
use crate::AppState;

// Diary entries snapshot ~55 nutrient rows each, so years of history reach
// hundreds of thousands of rows and tens of megabytes of JSON.
const MAX_BACKUP: usize = 512 * 1024 * 1024;
const MAX_ROWS: usize = 5_000_000;
const FORMAT: &str = "fitness-tracker-user-backup-v1";
// Parent rows precede their dependents. Only these tables may be restored.
const TABLES: &[&str] = &[
    "preferences", "profiles", "weigh_ins", "logged_days", "goals",
    "targets", "historical_targets", "foods", "food_nutrients", "portions",
    "barcodes", "recipes", "recipe_ingredients", "log_entries", "log_nutrients",
];
const USER_TABLES: &[&str] = &[
    "preferences", "profiles", "weigh_ins", "logged_days", "goals",
    "targets", "historical_targets", "foods", "recipes", "log_entries",
];

#[derive(Deserialize)]
struct RestoreRequest { backup: Value, confirmation: String }

#[derive(Serialize)]
struct RestoreResult { rows: usize }

fn rows<'a>(tables: &'a Map<String, Value>, name: &str) -> Result<&'a Vec<Value>, String> {
    tables.get(name).and_then(Value::as_array)
        .ok_or_else(|| format!("Missing or invalid table: {name}"))
}

fn validate(conn: &Connection, backup: &Value, user_id: &str) -> Result<usize, String> {
    if backup.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("Unsupported backup format".into());
    }
    // Backups cannot be reassigned to another user without rewriting every
    // ownership and reference. Require the original identity instead.
    if backup.get("user_id").and_then(Value::as_str) != Some(user_id) {
        return Err("Backup belongs to a different user".into());
    }
    let tables = backup.get("tables").and_then(Value::as_object).ok_or("Missing tables")?;
    if tables.len() != TABLES.len() || tables.keys().any(|name| !TABLES.contains(&name.as_str())) {
        return Err("Unexpected backup tables".into());
    }
    let mut count = 0;
    for &table in TABLES {
        let statement = conn.prepare(&format!("SELECT * FROM {table} LIMIT 0")).map_err(|e| e.to_string())?;
        let columns: BTreeSet<_> = statement.column_names().iter().map(|s| s.to_string()).collect();
        let rows = rows(tables, table)?;
        count += rows.len();
        if count > MAX_ROWS { return Err(format!("Backup has more than {MAX_ROWS} rows")); }
        for row in rows {
            let object = row.as_object().ok_or_else(|| format!("Invalid {table} row"))?;
            if object.keys().collect::<BTreeSet<_>>() != columns.iter().collect::<BTreeSet<_>>() {
                return Err(format!("Backup schema mismatch in {table}"));
            }
            if USER_TABLES.contains(&table) && object.get("user_id").and_then(Value::as_str) != Some(user_id) {
                return Err(format!("Unexpected owner in {table}"));
            }
            if object.values().any(|value| !value.is_null() && !value.is_string() && !value.is_number()) {
                return Err(format!("Invalid value in {table}"));
            }
        }
    }
    Ok(count)
}

fn sql_value(value: &Value) -> Result<SqlValue, String> {
    match value {
        Value::Null => Ok(SqlValue::Null),
        Value::String(s) => Ok(SqlValue::Text(s.clone())),
        Value::Number(n) => n.as_i64().map(SqlValue::Integer)
            .or_else(|| n.as_f64().filter(|n| n.is_finite()).map(SqlValue::Real))
            .ok_or("Invalid numeric value".into()),
        _ => Err("Invalid SQL value".into()),
    }
}

fn insert_rows(tx: &Transaction<'_>, table: &str, rows: &[Value]) -> Result<(), String> {
    if rows.is_empty() { return Ok(()); }
    let mut columns: Vec<_> = rows[0].as_object().ok_or("Invalid row")?.keys().cloned().collect();
    // SQLite's integer primary key for foods is an internal FTS rowid. Let
    // SQLite allocate it so restoring into a catalogued DB cannot collide.
    if table == "foods" { columns.retain(|column| column != "seq"); }
    let placeholders = vec!["?"; columns.len()].join(",");
    let sql = format!("INSERT INTO {table} ({}) VALUES ({placeholders})", columns.join(","));
    let mut statement = tx.prepare(&sql).map_err(|e| e.to_string())?;
    for row in rows {
        let object = row.as_object().ok_or("Invalid row")?;
        let values: Vec<_> = columns.iter().map(|column| sql_value(&object[column])).collect::<Result<_, _>>()?;
        statement.execute(params_from_iter(values)).map_err(|e| format!("Cannot restore {table}: {e}"))?;
    }
    Ok(())
}

fn restore(conn: &mut Connection, user_id: &str, backup: &Value) -> Result<usize, String> {
    let count = validate(conn, backup, user_id)?;
    let tables = backup["tables"].as_object().ok_or("Missing tables")?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for &table in TABLES {
        insert_rows(&tx, table, rows(tables, table)?)?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(count)
}

async fn restore_handler(State(state): State<AppState>, Json(request): Json<RestoreRequest>)
    -> Result<Json<RestoreResult>, (StatusCode, String)> {
    if request.confirmation != "RESTORE" {
        return Err((StatusCode::BAD_REQUEST, "Type RESTORE to confirm".into()));
    }
    let user_id = state.user_id.clone();
    let database = state.database.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = tracker_db::open_existing(&database).map_err(|e| e.to_string())?;
        restore(&mut conn, &user_id, &request.backup)
    }).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(|rows| Json(RestoreResult { rows }))
        .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

pub(super) fn route() -> Router<AppState> {
    Router::new().route("/api/v1/data/restore", post(restore_handler))
        .layer(DefaultBodyLimit::max(MAX_BACKUP))
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
