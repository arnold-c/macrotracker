//! Preview-first MacroFactor import and user data management.

use crate::{AppState, request_context::OwnerState as State};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
    path::Path,
};
use tracker_db::rusqlite::{Connection, params};

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;

const MAX_UPLOAD: usize = 32 * 1024 * 1024;
const MAX_ROWS: usize = 20_000;

#[derive(Serialize, Deserialize, Clone)]
struct PreviewRow {
    date: String,
    time: String,
    name: String,
    serving: String,
    quantity: f64,
    grams_per_serving: f64,
    nutrients: BTreeMap<String, f64>,
}

#[derive(Serialize, Deserialize, Clone)]
struct WeightRow {
    date: String,
    kg: f64,
}

#[derive(Serialize, Deserialize)]
struct Preview {
    zone: String,
    rows: Vec<PreviewRow>,
    weights: Vec<WeightRow>,
    skipped: usize,
    // The workbook is included so its profile, goal, targets and partial-day
    // flags are imported only after confirmation, never during preview.
    workbook: Option<Vec<u8>>,
    #[serde(default)]
    library: Vec<tracker_import::macrofactor_library::LibraryRow>,
}

#[derive(Serialize, Default)]
struct ImportResult {
    profile: bool,
    goal: bool,
    weigh_ins: usize,
    incomplete_days: usize,
    targets: usize,
    entries: usize,
    foods: usize,
    skipped: usize,
    library_foods: usize,
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())
}

fn parse_csv(bytes: &[u8]) -> Result<(Vec<PreviewRow>, usize), String> {
    let mut csv = csv::Reader::from_reader(bytes);
    let headers = csv.headers().map_err(|e| e.to_string())?.clone();
    let index = |name: &str| {
        headers
            .iter()
            .position(|h| h.trim_start_matches('\u{feff}') == name)
            .ok_or_else(|| format!("Missing food-log column: {name}"))
    };
    let (date, time, name, serving, qty, grams) = (
        index("Date")?,
        index("Time")?,
        index("Food Name")?,
        index("Serving Size")?,
        index("Serving Qty")?,
        index("Serving Weight (g)")?,
    );
    let mut rows = Vec::new();
    let mut skipped = 0;
    for record in csv.records() {
        let record = record.map_err(|e| e.to_string())?;
        let field = |i| record.get(i).unwrap_or("").trim();
        let (Ok(quantity), Ok(grams_per_serving)) =
            (field(qty).parse::<f64>(), field(grams).parse::<f64>())
        else {
            skipped += 1;
            continue;
        };
        if quantity <= 0.0
            || grams_per_serving <= 0.0
            || !quantity.is_finite()
            || !grams_per_serving.is_finite()
        {
            skipped += 1;
            continue;
        }
        let nutrients = headers
            .iter()
            .enumerate()
            .filter(|(_, h)| h.contains('('))
            .filter_map(|(i, h)| {
                field(i)
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .map(|n| (h.to_owned(), n))
            })
            .collect();
        rows.push(PreviewRow {
            date: field(date).into(),
            time: field(time).into(),
            name: field(name).into(),
            serving: field(serving).into(),
            quantity,
            grams_per_serving,
            nutrients,
        });
        if rows.len() > MAX_ROWS {
            return Err("Too many food rows".into());
        }
    }
    Ok((rows, skipped))
}

fn parse_weights(bytes: &[u8]) -> Result<Vec<WeightRow>, String> {
    use calamine::{DataType, Reader};
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("preview.xlsx");
    write_file(&path, bytes)?;
    let mut workbook = calamine::open_workbook_auto(&path).map_err(|e| e.to_string())?;
    let range = workbook
        .worksheet_range("Scale Weight")
        .map_err(|e| e.to_string())?;
    let mut rows = range.rows();
    let headers = rows.next().ok_or("Missing weight headers")?;
    let date = headers
        .iter()
        .position(|cell| cell.get_string() == Some("Date"))
        .ok_or("Missing Date column")?;
    let kg = headers
        .iter()
        .position(|cell| cell.get_string() == Some("Weight (kg)"))
        .ok_or("Missing Weight (kg) column")?;
    Ok(rows
        .filter_map(|row| {
            Some(WeightRow {
                date: row.get(date)?.as_date()?.to_string(),
                kg: row.get(kg)?.as_f64()?,
            })
        })
        .collect())
}

async fn preview(mut form: Multipart) -> Result<Json<Preview>, (StatusCode, String)> {
    let bad = |error: String| (StatusCode::BAD_REQUEST, error);
    let mut csv = None;
    let mut workbook = None;
    let mut zone = None;
    while let Some(field) = form.next_field().await.map_err(|e| bad(e.to_string()))? {
        let name = field.name().unwrap_or("").to_owned();
        match name.as_str() {
            "workbook" | "food_log" => {
                let suffix = if name == "workbook" { ".xlsx" } else { ".csv" };
                if !field
                    .file_name()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .ends_with(suffix)
                {
                    return Err(bad(format!("Expected a {suffix} export")));
                }
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| bad(e.to_string()))?
                    .to_vec();
                let slot = if name == "workbook" {
                    &mut workbook
                } else {
                    &mut csv
                };
                if slot.replace(bytes).is_some() {
                    return Err(bad("Duplicate file".into()));
                }
            }
            "zone" => zone = Some(field.text().await.map_err(|e| bad(e.to_string()))?),
            _ => return Err(bad("Unknown field".into())),
        }
    }
    if csv.is_none() && workbook.is_none() {
        return Err(bad("Choose an export".into()));
    }
    let zone = zone.unwrap_or_else(|| "UTC".into());
    zone.parse::<chrono_tz::Tz>()
        .map_err(|_| bad("Invalid IANA time zone".into()))?;
    tokio::task::spawn_blocking(move || {
        let (rows, skipped) = csv
            .as_deref()
            .map(parse_csv)
            .transpose()?
            .unwrap_or_default();
        let weights = workbook
            .as_deref()
            .map(parse_weights)
            .transpose()?
            .unwrap_or_default();
        let library = if let Some(bytes) = workbook.as_deref() {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let path = dir.path().join("library.xlsx");
            write_file(&path, bytes)?;
            tracker_import::macrofactor_library::parse(&path).map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };
        Ok(Json(Preview {
            library,
            zone,
            rows,
            weights,
            skipped,
            workbook,
        }))
    })
    .await
    .map_err(|e| bad(e.to_string()))?
    .map_err(bad)
}

fn csv_from_preview(rows: &[PreviewRow]) -> Result<Vec<u8>, String> {
    // Preserve the MacroFactor headers so the existing importer handles nutrient
    // snapshots and portion matching. Unknown nutrient headers are ignored there.
    let mut headers = vec![
        "Date".to_owned(),
        "Time".into(),
        "Food Name".into(),
        "Serving Size".into(),
        "Serving Qty".into(),
        "Serving Weight (g)".into(),
    ];
    for row in rows {
        for key in row.nutrients.keys() {
            if !headers.contains(key) {
                headers.push(key.clone());
            }
        }
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(&headers).map_err(|e| e.to_string())?;
    for row in rows {
        let record: Vec<_> = headers
            .iter()
            .map(|h| match h.as_str() {
                "Date" => row.date.clone(),
                "Time" => row.time.clone(),
                "Food Name" => row.name.clone(),
                "Serving Size" => row.serving.clone(),
                "Serving Qty" => row.quantity.to_string(),
                "Serving Weight (g)" => row.grams_per_serving.to_string(),
                _ => row
                    .nutrients
                    .get(h)
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            })
            .collect();
        writer.write_record(record).map_err(|e| e.to_string())?;
    }
    writer.into_inner().map_err(|e| e.to_string())
}

fn save(conn: &mut Connection, user_id: &str, preview: Preview) -> Result<ImportResult, String> {
    let zone: chrono_tz::Tz = preview.zone.parse().map_err(|_| "Invalid time zone")?;
    if preview.rows.len() > MAX_ROWS || preview.weights.len() > MAX_ROWS {
        return Err("Too many rows".into());
    }
    if preview
        .workbook
        .as_ref()
        .is_some_and(|bytes| bytes.len() > MAX_UPLOAD)
    {
        return Err("Workbook exceeds the size limit".into());
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut result = ImportResult {
        skipped: preview.skipped,
        ..Default::default()
    };
    let csv_bytes = if preview.rows.is_empty() {
        None
    } else {
        Some(csv_from_preview(&preview.rows)?)
    };
    if preview.library.len() > MAX_ROWS {
        return Err("Too many library rows".into());
    }
    // Validate every editable value before any write.
    for row in &preview.rows {
        let time = format!("{} {}", row.date, row.time);
        let format = if row.time.len() == 5 {
            "%Y-%m-%d %H:%M"
        } else {
            "%Y-%m-%d %H:%M:%S"
        };
        let local =
            chrono::NaiveDateTime::parse_from_str(&time, format).map_err(|e| e.to_string())?;
        use chrono::TimeZone;
        if zone.from_local_datetime(&local).earliest().is_none()
            || row.name.trim().is_empty()
            || row.quantity <= 0.0
            || row.grams_per_serving <= 0.0
            || !row.quantity.is_finite()
            || !row.grams_per_serving.is_finite()
            || row.nutrients.values().any(|v| !v.is_finite() || *v < 0.0)
        {
            return Err("Invalid food row: check name, date, time, portion and nutrients".into());
        }
    }
    for weight in &preview.weights {
        chrono::NaiveDate::parse_from_str(&weight.date, "%Y-%m-%d").map_err(|e| e.to_string())?;
        if !weight.kg.is_finite() || weight.kg <= 0.0 {
            return Err("Invalid weight".into());
        }
    }
    if let Some(bytes) = preview.workbook {
        let path = dir.path().join("export.xlsx");
        write_file(&path, &bytes)?;
        result.profile = tracker_import::macrofactor::import_profile(conn, &path, user_id)
            .map_err(|e| e.to_string())?;
        result.incomplete_days =
            tracker_import::macrofactor::import_partial_logging(conn, &path, user_id)
                .map_err(|e| e.to_string())?;
        result.targets = tracker_import::macrofactor::import_program_targets(conn, &path, user_id)
            .map_err(|e| e.to_string())?;
        tracker_import::macrofactor::import_reference_expenditure(conn, &path, user_id)
            .map_err(|e| e.to_string())?;
    }
    // Edited weights replace workbook rows rather than silently importing the originals.
    for row in preview.weights {
        let stamp = format!("{}T12:00:00Z", row.date);
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM weigh_ins WHERE user_id=?1 AND measured_at=?2 AND time_zone='UTC')",
            params![user_id, stamp], |r| r.get(0)).map_err(|e| e.to_string())?;
        if !exists {
            tracker_db::weigh_ins::add(
                conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id,
                    measured_at: &stamp,
                    local_date: &row.date,
                    time_zone: "UTC",
                    kg: row.kg,
                },
            )
            .map_err(|e| e.to_string())?;
            result.weigh_ins += 1;
        }
    }
    if let Some(bytes) = csv_bytes {
        let path = dir.path().join("macrofactor-upload.csv");
        write_file(&path, &bytes)?;
        let stats =
            tracker_import::macrofactor_food_log::import(conn, &path, user_id, &preview.zone)
                .map_err(|e| e.to_string())?;
        result.entries = stats.entries;
        result.foods = stats.foods;
        result.skipped += stats.skipped;
    }
    // Import the undated configuration only after all dated evidence, so its
    // canonical start is the earliest recorded day, regardless of row order.
    let workbook = dir.path().join("export.xlsx");
    if workbook.exists() {
        result.goal = tracker_import::macrofactor::import_goal(conn, &workbook, user_id)
            .map_err(|e| e.to_string())?;
    }
    result.library_foods =
        tracker_import::macrofactor_library::save(conn, user_id, &preview.library)
            .map_err(|e| e.to_string())?;
    Ok(result)
}

async fn confirm(
    State(state): State<AppState>,
    Json(preview): Json<Preview>,
) -> Result<Json<ImportResult>, (StatusCode, String)> {
    let user_id = state.user_id.clone();
    let database = state.database.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = tracker_db::open_existing(&database).map_err(|e| e.to_string())?;
        save(&mut conn, &user_id, preview)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map(Json)
    .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

// A lossless, table-oriented JSON backup, including referenced catalogue foods
// so disaster recovery needs no catalogue downloads. Unused catalogues and
// other users' records are excluded.
const BACKUP_FOODS: &str = "SELECT id FROM foods WHERE user_id=?1
    UNION SELECT food_id FROM log_entries WHERE user_id=?1
    UNION SELECT food_id FROM favorite_foods WHERE user_id=?1
    UNION SELECT i.food_id FROM recipe_ingredients i JOIN recipes r ON r.id=i.recipe_id WHERE r.user_id=?1
    UNION SELECT food_id FROM library_imports WHERE user_id=?1";
const USER_TABLES: &[(&str, &str)] = &[
    ("preferences", "user_id"),
    ("default_program_priors", "user_id"),
    ("profiles", "user_id"),
    ("weigh_ins", "user_id"),
    ("logged_days", "user_id"),
    ("goals", "user_id"),
    ("targets", "user_id"),
    ("historical_targets", "user_id"),
    ("reference_expenditure", "user_id"),
    ("favorite_foods", "user_id"),
    ("recipes", "user_id"),
    ("library_imports", "user_id"),
    ("log_entries", "user_id"),
    ("foods", "user_id"),
];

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
    for &(table, column) in USER_TABLES.iter().filter(|(table, _)| *table != "foods") {
        tables.insert(
            table.into(),
            table_rows(
                conn,
                &format!("SELECT * FROM {table} WHERE {column}=?1"),
                user_id,
            )?,
        );
    }
    // Retain shared catalogue ownership. Restore may insert missing catalogue
    // rows but never overwrite existing shared foods.
    tables.insert("foods".into(), table_rows(conn,
        &format!("SELECT * FROM foods WHERE id IN ({BACKUP_FOODS}) AND (user_id=?1 OR user_id IS NULL)"), user_id)?);
    for name in ["food_nutrients", "portions", "barcodes"] {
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

async fn export_csv(State(state): State<AppState>) -> Result<impl IntoResponse, StatusCode> {
    let user_id = state.user_id.clone();
    let archive = crate::with_db(state, move |conn| {
        csv_backup(conn, &user_id).map_err(tracker_db::rusqlite::Error::InvalidParameterName)
    })
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=fitness-tracker-csv-backup.zip",
            ),
        ],
        archive,
    ))
}

async fn export(State(state): State<AppState>) -> Result<impl IntoResponse, StatusCode> {
    let user_id = state.user_id.clone();
    let data = crate::with_db(state, move |conn| {
        backup(conn, &user_id).map_err(tracker_db::rusqlite::Error::InvalidParameterName)
    })
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=fitness-tracker-backup.json",
            ),
        ],
        Json(data),
    ))
}

fn clear_user(conn: &mut Connection, user_id: &str) -> tracker_db::rusqlite::Result<()> {
    let tx = conn.transaction()?;
    // Remove this user's logs first; other users may still log the shared
    // reference foods, which must remain untouched.
    for sql in [
        "DELETE FROM library_imports WHERE user_id=?1",
        "DELETE FROM favorite_foods WHERE user_id=?1",
        "DELETE FROM log_entries WHERE user_id=?1",
        "DELETE FROM recipe_ingredients WHERE recipe_id IN (SELECT id FROM recipes WHERE user_id=?1)",
        "DELETE FROM recipes WHERE user_id=?1",
        "DELETE FROM targets WHERE user_id=?1",
        "DELETE FROM historical_targets WHERE user_id=?1",
        "DELETE FROM reference_expenditure WHERE user_id=?1",
        "DELETE FROM default_program_priors WHERE user_id=?1",
        "DELETE FROM goals WHERE user_id=?1",
        "DELETE FROM logged_days WHERE user_id=?1",
        "DELETE FROM weigh_ins WHERE user_id=?1",
        "DELETE FROM profiles WHERE user_id=?1",
        "DELETE FROM preferences WHERE user_id=?1",
        "DELETE FROM foods WHERE user_id=?1",
    ] {
        tx.execute(sql, [user_id])?;
    }
    tx.commit()
}

#[derive(Deserialize)]
struct ResetRequest {
    confirmation: String,
}

async fn reset(
    State(state): State<AppState>,
    Json(request): Json<ResetRequest>,
) -> Result<StatusCode, StatusCode> {
    if request.confirmation != "RESET" {
        return Err(StatusCode::BAD_REQUEST);
    }
    let user_id = state.user_id.clone();
    crate::with_db(state, move |conn| clear_user(conn, &user_id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/import/macrofactor/preview", post(preview))
        .route("/api/v1/import/macrofactor/confirm", post(confirm))
        .route("/api/v1/data/export", get(export))
        .route("/api/v1/data/export/csv", get(export_csv))
        .route("/api/v1/data/reset", post(reset))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
}
