//! Owner-scoped recovery JSON/CSV snapshots and deliberate personal reset.
//! Portable import/recovery policies remain separate in restore.
use crate::{AppState, Owner};
use axum::{
    Json, Router,
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use serde::Deserialize;
use std::io::{Cursor, Write};
use tracker_db::rusqlite::Connection;
#[cfg(test)]
#[path = "personal_export_tests.rs"]
mod tests;

// A lossless, table-oriented JSON backup, including referenced catalogue foods
// so disaster recovery needs no catalogue downloads. Unused catalogues and
// other users' records are excluded.
const BACKUP_FOODS: &str = "SELECT id FROM foods WHERE user_id=?1
    UNION SELECT food_id FROM log_entries WHERE user_id=?1
    UNION SELECT food_id FROM favorite_foods WHERE user_id=?1
    UNION SELECT food_id FROM hidden_search_foods WHERE user_id=?1
    UNION SELECT i.food_id FROM recipe_ingredients i JOIN recipes r ON r.id=i.recipe_id WHERE r.user_id=?1
    UNION SELECT food_id FROM library_imports WHERE user_id=?1";
use crate::personal_data::{FOOD_CHILDREN, OWNER_TABLES, RESET_SQL};

pub(super) fn backup(conn: &Connection, user_id: &str) -> Result<serde_json::Value, String> {
    // A read transaction keeps every table from the same SQLite snapshot,
    // including while diary writes arrive on another connection.
    conn.execute_batch("BEGIN DEFERRED")
        .map_err(|e| e.to_string())?;
    let result = backup_tables(conn, user_id);
    conn.execute_batch("ROLLBACK").map_err(|e| e.to_string())?;
    result
}

pub(crate) fn backup_tables(conn: &Connection, user_id: &str) -> Result<serde_json::Value, String> {
    let mut tables = serde_json::Map::new();
    for &table in OWNER_TABLES.iter().filter(|table| **table != "foods") {
        tables.insert(
            table.into(),
            table_rows(
                conn,
                &format!("SELECT * FROM {table} WHERE user_id=?1"),
                user_id,
            )?,
        );
    }
    // Retain shared catalogue ownership. Restore may insert missing catalogue
    // rows but never overwrite existing shared foods.
    tables.insert("foods".into(), table_rows(conn,
        &format!("SELECT * FROM foods WHERE id IN ({BACKUP_FOODS}) AND (user_id=?1 OR user_id IS NULL)"), user_id)?);
    for &name in FOOD_CHILDREN {
        let sql = format!(
            "SELECT child.* FROM {name} child JOIN foods f ON f.id=child.food_id
            WHERE f.id IN ({BACKUP_FOODS}) AND (f.user_id=?1 OR f.user_id IS NULL)"
        );
        tables.insert(name.into(), table_rows(conn, &sql, user_id)?);
    }
    for (name, sql) in [
        (
            "log_nutrients",
            "SELECT n.* FROM log_nutrients n JOIN log_entries e ON e.id=n.entry_id WHERE e.user_id=?1",
        ),
        (
            "recipe_ingredients",
            "SELECT i.* FROM recipe_ingredients i JOIN recipes r ON r.id=i.recipe_id WHERE r.user_id=?1",
        ),
    ] {
        tables.insert(name.into(), table_rows(conn, sql, user_id)?);
    }
    Ok(
        serde_json::json!({"format": "fitness-tracker-user-backup-v1", "user_id": user_id, "tables": tables}),
    )
}

pub(super) fn row_to_object(
    row: &tracker_db::rusqlite::Row<'_>,
    columns: &[String],
) -> tracker_db::rusqlite::Result<serde_json::Map<String, serde_json::Value>> {
    use tracker_db::rusqlite::types::ValueRef;
    let mut object = serde_json::Map::new();
    for (i, key) in columns.iter().enumerate() {
        let value = match row.get_ref(i)? {
            ValueRef::Null => serde_json::Value::Null,
            ValueRef::Integer(n) => n.into(),
            ValueRef::Real(n) => serde_json::json!(n),
            ValueRef::Text(s) => String::from_utf8_lossy(s).to_string().into(),
            ValueRef::Blob(_) => serde_json::Value::Null,
        };
        object.insert(key.clone(), value);
    }
    Ok(object)
}

fn table_rows(conn: &Connection, sql: &str, user_id: &str) -> Result<serde_json::Value, String> {
    let mut statement = conn.prepare(sql).map_err(|e| e.to_string())?;
    let columns: Vec<_> = statement
        .column_names()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let rows = statement
        .query_map([user_id], |row| {
            row_to_object(row, &columns).map(serde_json::Value::Object)
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map(serde_json::Value::Array)
        .map_err(|e| e.to_string())
}

fn csv_backup(conn: &Connection, user_id: &str) -> Result<Vec<u8>, String> {
    use zip::{ZipWriter, write::SimpleFileOptions};
    let snapshot = backup(conn, user_id)?;
    let tables = snapshot["tables"]
        .as_object()
        .ok_or("Missing backup tables")?;
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (table, rows) in tables {
        let rows = rows.as_array().ok_or("Invalid backup table")?;
        // Query the schema so empty tables still have a header row.
        let statement = conn
            .prepare(&format!("SELECT * FROM {table} LIMIT 0"))
            .map_err(|e| e.to_string())?;
        let columns: Vec<_> = statement
            .column_names()
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut writer = csv::Writer::from_writer(Vec::new());
        writer.write_record(&columns).map_err(|e| e.to_string())?;
        for row in rows {
            let row = row.as_object().ok_or("Invalid backup row")?;
            let values: Vec<_> = columns
                .iter()
                .map(|column| match row.get(column) {
                    None | Some(serde_json::Value::Null) => String::new(),
                    Some(serde_json::Value::String(text)) => text.clone(),
                    Some(value) => value.to_string(),
                })
                .collect();
            writer.write_record(values).map_err(|e| e.to_string())?;
        }
        let bytes = writer.into_inner().map_err(|e| e.to_string())?;
        archive
            .start_file(format!("{table}.csv"), SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        archive.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    archive
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|e| e.to_string())
}

pub(crate) fn export_disposition(filename: &str) -> String {
    format!(
        "attachment; filename={}_{}",
        chrono::Utc::now().format("%Y-%m-%d_%H-%M-%SZ"),
        filename
    )
}

#[test]
fn export_filename_starts_with_utc_timestamp() {
    let disposition = export_disposition("fitness-tracker-backup.json");
    let filename = disposition.strip_prefix("attachment; filename=").unwrap();
    let timestamp = filename
        .strip_suffix("_fitness-tracker-backup.json")
        .unwrap();
    assert!(chrono::NaiveDateTime::parse_from_str(timestamp, "%Y-%m-%d_%H-%M-%SZ").is_ok());
}

async fn export_csv(state: Owner) -> Result<impl IntoResponse, StatusCode> {
    let archive = state
        .db(move |conn, user_id| {
            csv_backup(conn, user_id).map_err(tracker_db::rusqlite::Error::InvalidParameterName)
        })
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                export_disposition("fitness-tracker-csv-backup.zip"),
            ),
        ],
        archive,
    ))
}

async fn export(state: Owner) -> Result<impl IntoResponse, StatusCode> {
    let data = state
        .db(move |conn, user_id| {
            backup(conn, user_id).map_err(tracker_db::rusqlite::Error::InvalidParameterName)
        })
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (
                header::CONTENT_DISPOSITION,
                export_disposition("fitness-tracker-backup.json"),
            ),
        ],
        Json(data),
    ))
}

fn clear_user(conn: &mut Connection, user_id: &str) -> tracker_db::rusqlite::Result<()> {
    let tx = conn.transaction()?;
    // Remove this user's logs first; other users may still log the shared
    // reference foods, which must remain untouched.
    for sql in RESET_SQL {
        tx.execute(sql, [user_id])?;
    }
    tx.commit()
}

#[derive(Deserialize)]
struct ResetRequest {
    confirmation: String,
}

async fn reset(state: Owner, Json(request): Json<ResetRequest>) -> Result<StatusCode, StatusCode> {
    if request.confirmation != "RESET" {
        return Err(StatusCode::BAD_REQUEST);
    }
    state
        .db(move |conn, user_id| clear_user(conn, user_id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/data/export", get(export))
        .route("/api/v1/data/export/csv", get(export_csv))
        .route("/api/v1/data/reset", post(reset))
        .layer(axum::extract::DefaultBodyLimit::max(32 * 1024 * 1024))
}
