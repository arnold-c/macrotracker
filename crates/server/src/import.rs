//! Preview-first MacroFactor ingestion.

use crate::AppState;
use crate::Owner;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart},
    http::StatusCode,
    routing::post,
};
use serde::{Deserialize, Serialize};
use tracker_db::rusqlite::Connection;

#[cfg(test)]
#[path = "import_record_tests.rs"]
mod record_tests;
#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "import_workbook_tests.rs"]
mod workbook_tests;

const MAX_UPLOAD: usize = 32 * 1024 * 1024;
const MAX_ROWS: usize = 20_000;

use tracker_import::macrofactor_food_log::{
    ReviewedRow as PreviewRow, parse_preview_rows as parse_csv,
};

#[derive(Serialize, Deserialize, Clone)]
struct WeightRow {
    date: String,
    kg: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    zone: String,
    rows: Vec<PreviewRow>,
    weights: Vec<WeightRow>,
    skipped: usize,
    // Bytes never cross the preview/confirmation JSON contract.
    #[serde(skip)]
    workbook: Option<std::sync::Arc<Vec<u8>>>,
    #[serde(default)]
    workbook_id: Option<String>,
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

fn parse_weights<RS: std::io::Read + std::io::Seek>(
    workbook: &mut calamine::Sheets<RS>,
) -> Result<Vec<WeightRow>, String> {
    use calamine::{DataType, Reader};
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

async fn preview(owner: Owner, mut form: Multipart) -> Result<Json<Preview>, (StatusCode, String)> {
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
        let mut opened = workbook
            .as_deref()
            .map(tracker_import::macrofactor::open_xlsx)
            .transpose()
            .map_err(|error| error.to_string())?;
        let weights = opened
            .as_mut()
            .map(parse_weights)
            .transpose()?
            .unwrap_or_default();
        let library = opened
            .as_mut()
            .map(tracker_import::macrofactor_library::parse)
            .transpose()
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        drop(opened);
        let workbook_id = workbook
            .map(|bytes| {
                crate::import_staging::retain(
                    owner.database.as_ref().clone(),
                    owner.user_id.to_string(),
                    bytes,
                )
            })
            .transpose()?;
        Ok(Json(Preview {
            library,
            zone,
            rows,
            weights,
            skipped,
            workbook: None,
            workbook_id,
        }))
    })
    .await
    .map_err(|e| bad(e.to_string()))?
    .map_err(bad)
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
    let mut result = ImportResult {
        skipped: preview.skipped,
        ..Default::default()
    };
    if preview.library.len() > MAX_ROWS {
        return Err("Too many library rows".into());
    }
    // Validate every editable value before any write.
    for row in &preview.rows {
        row.validate_reviewed(zone)?;
    }
    for weight in &preview.weights {
        chrono::NaiveDate::parse_from_str(&weight.date, "%Y-%m-%d").map_err(|e| e.to_string())?;
        if !weight.kg.is_finite() || weight.kg <= 0.0 {
            return Err("Invalid weight".into());
        }
    }
    let mut workbook = preview
        .workbook
        .as_deref()
        .map(|bytes| tracker_import::macrofactor::open_xlsx(bytes.as_slice()))
        .transpose()
        .map_err(|error| error.to_string())?;
    let stats = tracker_import::macrofactor::import_workbook(
        conn,
        workbook.as_mut(),
        user_id,
        |_, _| Ok(()),
        |conn| {
            // Edited weights replace workbook rows rather than silently importing the originals.
            for row in preview.weights {
                let stamp = format!("{}T12:00:00Z", row.date);
                let exists = tracker_db::weigh_ins::exists_at(conn, user_id, &stamp, "UTC")
                    .map_err(|e| e.to_string())?;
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
            if !preview.rows.is_empty() {
                let stats = tracker_import::macrofactor_food_log::save_reviewed(
                    conn,
                    user_id,
                    "macrofactor-upload.csv",
                    &preview.zone,
                    &preview.rows,
                )
                .map_err(|error| error.to_string())?;
                result.entries = stats.entries;
                result.foods = stats.foods;
                result.skipped += stats.skipped;
            }
            Ok(())
        },
    )
    .map_err(|error| error.to_string())?;
    result.profile = stats.profile;
    result.goal = stats.goal;
    result.incomplete_days = stats.incomplete_days;
    result.targets = stats.targets;
    result.library_foods =
        tracker_import::macrofactor_library::save(conn, user_id, &preview.library)
            .map_err(|e| e.to_string())?;
    Ok(result)
}

async fn confirm(
    state: Owner,
    Json(mut preview): Json<Preview>,
) -> Result<Json<ImportResult>, (StatusCode, String)> {
    let Owner { user_id, database } = state;
    tokio::task::spawn_blocking(move || {
        let mut conn = tracker_db::open_existing(&database).map_err(|e| e.to_string())?;
        let lease = preview
            .workbook_id
            .as_deref()
            .map(|id| {
                crate::import_staging::acquire(database.as_ref().clone(), user_id.to_string(), id)
            })
            .transpose()?;
        preview.workbook = lease.as_ref().map(|lease| lease.bytes.clone());
        save(&mut conn, &user_id, preview)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map(Json)
    .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

pub(super) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/import/macrofactor/preview", post(preview))
        .route("/api/v1/import/macrofactor/confirm", post(confirm))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
}
