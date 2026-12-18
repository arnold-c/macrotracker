//! Personal records copied into the authenticated owner's account, not a
//! credential/account restore. Reuse the transactional review/merge engine.
use super::{
    ApiError, Choice, Conflict, FORMAT, Report, Resolutions, RestoreResult, SPECS, add_conflict,
    blocking, find, is_user_backup, process, row_ownership, rows, sql_value, undated_configuration,
    validate, with_additive_defaults,
};
use crate::AppState;
use crate::Owner;
use axum::routing::get;
use axum::{Json, Router, http::StatusCode, routing::post};
use serde::Deserialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use tracker_db::rusqlite::{Connection, TransactionBehavior, params_from_iter};

const PORTABLE_FORMAT: &str = "macro-tracker-personal-data-v1";
/// Written before the Macro Tracker rename; still importable.
const LEGACY_PORTABLE_FORMAT: &str = "fitness-tracker-personal-data-v1";
const CATEGORIES: &[&str] = &[
    "diary",
    "library",
    "weights",
    "programs",
    "profile",
    "preferences",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportRequest {
    backup: Value,
    categories: Vec<String>,
    #[serde(default)]
    resolutions: Resolutions,
    confirmation: Option<String>,
}

/// Stable, destination-scoped UUIDs make repeat imports idempotent without
/// linking private records back to another account. Neither names nor barcodes
/// are used to guess food identity.
fn copy_id(destination: &str, source: &str, table: &str, id: &str) -> String {
    let bytes = Sha256::digest(serde_json::to_vec(&(destination, source, table, id)).unwrap());
    let mut uuid: [u8; 16] = bytes[..16].try_into().unwrap();
    uuid[6] = (uuid[6] & 0x0f) | 0x80;
    uuid[8] = (uuid[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(uuid).to_string()
}
fn text<'a>(row: &'a Value, column: &str) -> Result<&'a str, String> {
    row.get(column)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing {column}"))
}
fn live(row: &Value) -> bool {
    row.get("deleted_at").is_none_or(Value::is_null)
}

/// Validate the entire source before selection, then build a self-contained
/// selected graph. References must be present in the file: never attach to a
/// guessed database ID belonging to another user. Old recovery files are
/// accepted only if they contain all referenced foods/portions.
fn prepare(
    conn: &Connection,
    destination: &str,
    input: &Value,
    categories: &[String],
) -> Result<Value, String> {
    if categories.is_empty() || categories.iter().any(|c| !CATEGORIES.contains(&c.as_str())) {
        return Err("Select at least one valid import category".into());
    }
    let mut backup = with_additive_defaults(input);
    let format = text(&backup, "format")?;
    if !matches!(format, PORTABLE_FORMAT | LEGACY_PORTABLE_FORMAT) && !is_user_backup(Some(format))
    {
        return Err("Unsupported personal data format".into());
    }
    backup["format"] = FORMAT.into();
    let source = text(&backup, "user_id")?.to_owned();
    let tables = backup["tables"].as_object().ok_or("Missing tables")?;
    let selected = |category: &str| categories.iter().any(|c| c == category);
    if selected("programs")
        && rows(tables, "goals")?
            .iter()
            .any(|row| !matches!(row["superseded"].as_i64(), Some(0 | 1)))
    {
        return Err("Goals & Programs requires canonical history with superseded metadata. Create a new export from the upgraded source instance; personal import does not repair legacy history.".into());
    }
    validate(conn, &backup, &source)?;
    let destination_first = if selected("programs") {
        tracker_db::programs::first_recorded_day(conn, destination).map_err(|e| e.to_string())?
    } else {
        None
    };
    let mut output: Map<String, Value> = SPECS
        .iter()
        .map(|s| (s.table.into(), Value::Array(vec![])))
        .collect();
    let mut foods = BTreeSet::new();
    let mut entries = BTreeSet::new();
    if selected("diary") {
        for entry in rows(tables, "log_entries")?.iter().filter(|r| live(r)) {
            entries.insert(text(entry, "id")?.to_owned());
            foods.insert(text(entry, "food_id")?.to_owned());
        }
    }
    let library_roots: BTreeSet<String> = if selected("library") {
        rows(tables, "foods")?
            .iter()
            .filter(|f| {
                live(f)
                    && f["user_id"].as_str() == Some(&source)
                    && f["library_hidden"].as_i64() != Some(1)
            })
            .map(|f| text(f, "id").map(str::to_owned))
            .collect::<Result<_, _>>()?
    } else {
        BTreeSet::new()
    };
    foods.extend(library_roots.iter().cloned());
    if selected("library") {
        for table in ["favorite_foods", "hidden_search_foods"] {
            for row in rows(tables, table)? {
                foods.insert(text(row, "food_id")?.to_owned());
            }
        }
    }
    let mut recipes = BTreeSet::new();
    // Bound depth/work before importing nested recipes or diary variants.
    let mut depth = 0;
    loop {
        depth += 1;
        if depth > 32 {
            return Err("Recipe dependency graph exceeds 32 levels".into());
        }
        let before = (foods.len(), recipes.len());
        for recipe in rows(tables, "recipes")? {
            if foods.contains(text(recipe, "food_id")?) {
                recipes.insert(text(recipe, "id")?.to_owned());
                if let Some(original) = recipe["original_recipe_food_id"].as_str() {
                    foods.insert(original.to_owned());
                }
            }
        }
        for ingredient in rows(tables, "recipe_ingredients")? {
            if recipes.contains(text(ingredient, "recipe_id")?) {
                foods.insert(text(ingredient, "food_id")?.to_owned());
            }
        }
        if before == (foods.len(), recipes.len()) {
            break;
        }
    }
    reject_recipe_cycles(tables, &recipes)?;
    let source_foods: BTreeMap<_, _> = rows(tables, "foods")?
        .iter()
        .map(|f| text(f, "id").map(|id| (id.to_owned(), f)))
        .collect::<Result<_, _>>()?;
    if foods.iter().any(|id| !source_foods.contains_key(id)) {
        return Err("Missing food dependency. Create a new export with referenced catalogue foods included.".into());
    }
    // Private same-owner records retain identity; cross-account copies and
    // bundled catalogue snapshots get scoped UUIDs, never shared ownership.
    let mapped_id = |table: &str, id: &str| -> String {
        let private = table != "foods"
            || source_foods
                .get(id)
                .is_some_and(|f| !f["user_id"].is_null());
        if source == destination && private {
            id.to_owned()
        } else {
            copy_id(destination, &source, table, id)
        }
    };
    let parent_ids: BTreeMap<&str, BTreeSet<&str>> = SPECS
        .iter()
        .filter(|s| s.pk == ["id"])
        .map(|s| {
            rows(tables, s.table)
                .and_then(|rs| {
                    rs.iter()
                        .map(|r| text(r, "id"))
                        .collect::<Result<BTreeSet<_>, _>>()
                })
                .map(|ids| (s.table, ids))
        })
        .collect::<Result<_, _>>()?;
    let catalogue_portions: BTreeSet<&str> = rows(tables, "portions")?
        .iter()
        .filter(|p| {
            p["food_id"]
                .as_str()
                .and_then(|id| source_foods.get(id))
                .is_some_and(|f| f["user_id"].is_null())
        })
        .map(|p| text(p, "id"))
        .collect::<Result<_, _>>()?;
    for spec in SPECS {
        for row in rows(tables, spec.table)? {
            let include = match spec.table {
                "log_entries" => entries.contains(text(row, "id")?),
                "log_nutrients" => entries.contains(text(row, "entry_id")?),
                "logged_days" => selected("diary") && live(row),
                "foods" => foods.contains(text(row, "id")?),
                "food_nutrients" | "portions" | "barcodes" => foods.contains(text(row, "food_id")?),
                "recipes" => recipes.contains(text(row, "id")?),
                "recipe_ingredients" => recipes.contains(text(row, "recipe_id")?),
                "favorite_foods" | "hidden_search_foods" => selected("library"),
                "weigh_ins" => selected("weights") && live(row),
                "goals"
                | "targets"
                | "default_program_priors"
                | "historical_targets"
                | "reference_expenditure" => selected("programs") && live(row),
                "profiles" => selected("profile") && live(row),
                "preferences" => selected("preferences") && live(row),
                // Background queues are operational state, not personal logs.
                "library_imports" => false,
                _ => false,
            };
            if !include {
                continue;
            }
            let mut incoming = row.clone();
            if spec.pk == ["id"] {
                let id = text(row, "id")?;
                // Catalogue portions must also be copied, even for same-owner
                // imports; otherwise their IDs collide with shared portions.
                let copied_portion = spec.table == "portions" && catalogue_portions.contains(id);
                incoming["id"] = if copied_portion {
                    copy_id(destination, &source, "portions", id)
                } else {
                    mapped_id(spec.table, id)
                }
                .into();
            }
            if incoming.get("user_id").is_some() {
                incoming["user_id"] = destination.into();
            }
            // A pending configuration has no source history. Mirror the DB's
            // coverage binding in preview so copying it onto recorded data is
            // deterministic and repeat imports do not invent a new conflict.
            if spec.table == "goals"
                && incoming["started_on"].is_null()
                && incoming["superseded"].as_i64() == Some(0)
            {
                incoming["started_on"] = destination_first.clone().into();
            }
            for (column, parent) in spec.fks {
                if let Some(id) = row[*column].as_str() {
                    if !parent_ids.get(parent).is_some_and(|ids| ids.contains(id)) {
                        return Err(format!("Missing {parent} dependency for {}", spec.table));
                    }
                    let copied_portion = *parent == "portions" && catalogue_portions.contains(id);
                    incoming[*column] = if copied_portion {
                        copy_id(destination, &source, parent, id)
                    } else {
                        mapped_id(parent, id)
                    }
                    .into();
                }
            }
            if spec.table == "foods" {
                if row["user_id"].is_null() {
                    incoming["source"] = "import".into();
                    incoming["catalogue"] = Value::Null;
                }
                if source != destination || row["user_id"].is_null() {
                    incoming["source_id"] =
                        format!("personal:{}", incoming["id"].as_str().unwrap()).into();
                }
                if !library_roots.contains(text(row, "id")?) {
                    use tracker_db::rusqlite::OptionalExtension;
                    let hidden: Option<i64> = conn
                        .query_row(
                            "SELECT library_hidden FROM foods WHERE id=?1 AND user_id=?2",
                            tracker_db::rusqlite::params![incoming["id"].as_str(), destination],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| e.to_string())?;
                    incoming["library_hidden"] = hidden.unwrap_or(1).into();
                }
            }
            output
                .get_mut(spec.table)
                .unwrap()
                .as_array_mut()
                .unwrap()
                .push(incoming);
        }
    }
    let result = serde_json::json!({"format": FORMAT, "user_id": destination, "tables": output});
    validate(conn, &result, destination)?;
    Ok(result)
}

fn reject_recipe_cycles(
    tables: &Map<String, Value>,
    selected: &BTreeSet<String>,
) -> Result<(), String> {
    let food_for_recipe: BTreeMap<_, _> = rows(tables, "recipes")?
        .iter()
        .filter(|r| r["id"].as_str().is_some_and(|id| selected.contains(id)))
        .map(|r| Ok((text(r, "id")?, text(r, "food_id")?)))
        .collect::<Result<_, String>>()?;
    let mut graph: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for ingredient in rows(tables, "recipe_ingredients")?
        .iter()
        .filter(|r| live(r))
    {
        if let Some(food) = food_for_recipe.get(text(ingredient, "recipe_id")?) {
            graph
                .entry(food)
                .or_default()
                .push(text(ingredient, "food_id")?);
        }
    }
    fn visit<'a>(
        food: &'a str,
        graph: &BTreeMap<&'a str, Vec<&'a str>>,
        active: &mut BTreeSet<&'a str>,
        done: &mut BTreeSet<&'a str>,
    ) -> Result<(), String> {
        if done.contains(food) {
            return Ok(());
        }
        if active.len() >= 32 || !active.insert(food) {
            return Err("Cyclic or overly deep recipe graph".into());
        }
        for child in graph.get(food).into_iter().flatten() {
            visit(child, graph, active, done)?;
        }
        active.remove(food);
        done.insert(food);
        Ok(())
    }
    let mut done = BTreeSet::new();
    for food in graph.keys() {
        visit(food, &graph, &mut BTreeSet::new(), &mut done)?;
    }
    Ok(())
}

// Merging programs must preserve valid, non-overlapping intervals. Pending
// configurations and superseded versions have no fake calendar boundaries.
fn validate_program_merge(
    conn: &Connection,
    owner: &str,
    tables: &Map<String, Value>,
    resolutions: &Resolutions,
) -> Result<(), String> {
    let incoming = rows(tables, "goals")?;
    if incoming.is_empty() {
        return Ok(());
    }
    let spec = SPECS.iter().find(|s| s.table == "goals").unwrap();
    let mut projected: BTreeMap<String, Map<String, Value>> = conn
        .prepare("SELECT * FROM goals WHERE user_id=?1")
        .map_err(|e| e.to_string())
        .and_then(|mut statement| {
            let columns: Vec<String> = statement
                .column_names()
                .iter()
                .map(|s| s.to_string())
                .collect();
            let values = statement
                .query_map([owner], |r| {
                    crate::personal_export::row_to_object(r, &columns)
                })
                .map_err(|e| e.to_string())?
                .collect::<tracker_db::rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())?;
            Ok(values
                .into_iter()
                .map(|row| (row["id"].as_str().unwrap().to_owned(), row))
                .collect())
        })?;
    for (index, value) in incoming.iter().enumerate() {
        let row = value.as_object().ok_or("Invalid goal")?;
        let mut id = text(value, "id")?.to_owned();
        if let Some(existing) = find(conn, spec, row)? {
            if !row_ownership(conn, spec, &existing, owner)?.0 {
                continue;
            }
            let conflict = format!("goals:{index}");
            if resolutions.choice(&conflict) != Some(Choice::Replace) {
                continue;
            }
            id = existing["id"].as_str().ok_or("Missing goal ID")?.to_owned();
        }
        projected.insert(id, row.clone());
    }
    let mut intervals = Vec::new();
    let mut undated = 0;
    for row in projected.values() {
        let date = |column: &str| {
            row[column]
                .as_str()
                .ok_or("Invalid program date")
                .and_then(|s| {
                    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                        .map_err(|_| "Invalid program date")
                })
        };
        let superseded = row["superseded"].as_i64() == Some(1);
        if superseded && (!row["started_on"].is_null() || !row["ended_on"].is_null()) {
            return Err("Superseded configuration cannot have a program interval".into());
        }
        if undated_configuration(row) {
            if !row["ended_on"].is_null() {
                return Err("Undated configuration cannot have a program end".into());
            }
            undated += usize::from(!superseded && row["deleted_at"].is_null());
            continue;
        }
        let start = date("started_on")?;
        let end = if row["ended_on"].is_null() {
            None
        } else {
            Some(date("ended_on")?)
        };
        if end.is_some_and(|end| end < start) {
            return Err("Program ends before it starts".into());
        }
        if start <= chrono::NaiveDate::from_ymd_opt(1, 1, 1).unwrap()
            || row["started_on"].as_str() != Some(start.to_string().as_str())
            || row["ended_on"]
                .as_str()
                .is_some_and(|s| end.is_some_and(|d| s != d.to_string()))
        {
            return Err("Invalid or placeholder program date; export again from the repaired source database".into());
        }
        if row["deleted_at"].is_null() {
            intervals.push((start, end));
        }
    }
    if undated > 1 || (undated > 0 && !intervals.is_empty()) {
        return Err("Goals & Programs would contain an undated configuration alongside another program; review the current configuration first.".into());
    }
    intervals.sort_by_key(|(start, _)| *start);
    if intervals
        .windows(2)
        .any(|pair| pair[0].1.is_none_or(|end| end >= pair[1].0))
    {
        return Err("Goals & Programs would overlap existing dated programs. Import other categories separately or reconcile program boundaries first; no records were changed.".into());
    }
    Ok(())
}

/// Missing child values are explicit removal conflicts, not implicit zeroes.
fn transfer(
    conn: &mut Connection,
    owner: &str,
    backup: &Value,
    resolutions: &Resolutions,
    apply: bool,
) -> Result<Report, String> {
    validate(conn, backup, owner)?;
    let tables = backup["tables"].as_object().ok_or("Missing tables")?;
    let tx = conn
        .transaction_with_behavior(if apply {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        })
        .map_err(|e| e.to_string())?;
    let mut report = process(&tx, owner, tables, resolutions, false)?;
    // Mirror parent remapping for natural-key matches before reviewing absent
    // children; a re-import may have different source IDs for the same parent.
    let mut remap: BTreeMap<(&str, String), String> = BTreeMap::new();
    let mut matched: BTreeMap<(&str, String), Map<String, Value>> = BTreeMap::new();
    for spec in SPECS.iter().filter(|s| s.pk == ["id"]) {
        for source in rows(tables, spec.table)? {
            let old = text(source, "id")?.to_owned();
            let mut incoming = source.as_object().ok_or("Invalid parent")?.clone();
            for (column, parent) in spec.fks {
                if let Some(id) = source[*column].as_str() {
                    if let Some(mapped) = remap.get(&(*parent, id.to_owned())) {
                        incoming.insert((*column).into(), mapped.clone().into());
                    }
                }
            }
            if let Some(existing) = find(&tx, spec, &incoming)? {
                if row_ownership(&tx, spec, &existing, owner)?.0 {
                    remap.insert(
                        (spec.table, old.clone()),
                        existing["id"].as_str().ok_or("Missing parent ID")?.into(),
                    );
                    matched.insert((spec.table, old), existing);
                }
            }
        }
    }
    let mut removals = Vec::new();
    for (child, parent, foreign_key, identity) in [
        ("food_nutrients", "foods", "food_id", "nutrient_key"),
        ("barcodes", "foods", "food_id", "gtin"),
        ("log_nutrients", "log_entries", "entry_id", "nutrient_key"),
        ("recipe_ingredients", "recipes", "recipe_id", "position"),
    ] {
        let child_spec = SPECS.iter().find(|s| s.table == child).unwrap();
        let mut incoming_keys: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for row in rows(tables, child)? {
            incoming_keys
                .entry(text(row, foreign_key)?)
                .or_default()
                .insert(row[identity].to_string());
        }
        for incoming_parent in rows(tables, parent)? {
            let source_id = text(incoming_parent, "id")?;
            let Some(existing_parent) = matched.get(&(parent, source_id.to_owned())) else {
                continue;
            };
            let target_id = existing_parent["id"].as_str().ok_or("Missing parent ID")?;
            let mut statement = tx
                .prepare(&format!("SELECT * FROM {child} WHERE {foreign_key}=?1"))
                .map_err(|e| e.to_string())?;
            let columns: Vec<String> = statement
                .column_names()
                .iter()
                .map(|s| s.to_string())
                .collect();
            let existing = statement
                .query_map([target_id], |r| {
                    crate::personal_export::row_to_object(r, &columns)
                })
                .map_err(|e| e.to_string())?
                .collect::<tracker_db::rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())?;
            for row in existing {
                if incoming_keys
                    .get(source_id)
                    .is_some_and(|keys| keys.contains(&row[identity].to_string()))
                {
                    continue;
                }
                let key = child_spec
                    .pk
                    .iter()
                    .map(|k| row[*k].to_string())
                    .collect::<Vec<_>>()
                    .join(":");
                let id = format!("remove:{child}:{}", copy_id(owner, "removal", child, &key));
                let choice = resolutions.choice(&id);
                let stats = report.tables.entry(child).or_default();
                if choice == Some(Choice::Replace) {
                    stats.replaced += 1;
                    removals.push((child_spec, row.clone()));
                } else {
                    stats.kept += 1;
                }
                if choice.is_none() {
                    report.unresolved += 1;
                }
                add_conflict(
                    &mut report,
                    Conflict {
                        id,
                        table: child,
                        label: format!("{child} · {} (absent from import)", row[identity]),
                        replaceable: true,
                        differing: vec!["record".into()],
                        existing: Map::from_iter([("record".into(), Value::Object(row))]),
                        incoming: Map::from_iter([(
                            "record".into(),
                            Value::from("Remove this obsolete value"),
                        )]),
                    },
                );
            }
        }
    }
    if report.unresolved == 0 {
        validate_program_merge(&tx, owner, tables, resolutions)?;
    }
    if apply {
        if report.unresolved > 0 {
            return Err(format!(
                "{} conflicts still need a decision",
                report.unresolved
            ));
        }
        process(&tx, owner, tables, resolutions, true)?;
        for (spec, row) in removals {
            let filter = spec
                .pk
                .iter()
                .map(|c| format!("{c}=?"))
                .collect::<Vec<_>>()
                .join(" AND ");
            let values = spec
                .pk
                .iter()
                .map(|c| sql_value(&row[*c]))
                .collect::<Result<Vec<_>, _>>()?;
            tx.execute(
                &format!("DELETE FROM {} WHERE {filter}", spec.table),
                params_from_iter(values),
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(report)
}

async fn export_handler(state: Owner) -> Result<impl axum::response::IntoResponse, ApiError> {
    let backup = blocking(state, |conn, owner| {
        let mut backup = crate::personal_export::backup(conn, owner)?;
        backup["format"] = PORTABLE_FORMAT.into();
        // Remove operational queues and tombstones via the same selection
        // used by import, while keeping the source IDs in the export.
        let all = CATEGORIES.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut selected = prepare(conn, owner, &backup, &all)?;
        selected["format"] = PORTABLE_FORMAT.into();
        Ok(selected)
    })
    .await?;
    Ok((
        [(
            axum::http::header::CONTENT_DISPOSITION,
            crate::personal_export::export_disposition("fitness-tracker-personal-data.json"),
        )],
        Json(backup),
    ))
}
async fn preview_handler(
    state: Owner,
    Json(input): Json<ImportRequest>,
) -> Result<Json<Report>, ApiError> {
    blocking(state, move |conn, owner| {
        let backup = prepare(conn, owner, &input.backup, &input.categories)?;
        transfer(conn, owner, &backup, &Resolutions::default(), false)
    })
    .await
    .map(Json)
}
async fn import_handler(
    state: Owner,
    Json(input): Json<ImportRequest>,
) -> Result<Json<RestoreResult>, ApiError> {
    if input.confirmation.as_deref() != Some("IMPORT") {
        return Err((StatusCode::BAD_REQUEST, "Type IMPORT to confirm".into()));
    }
    blocking(state, move |conn, owner| {
        let backup = prepare(conn, owner, &input.backup, &input.categories)?;
        let report = transfer(conn, owner, &backup, &input.resolutions, true)?;
        Ok(RestoreResult {
            rows: report.changed(),
            report,
        })
    })
    .await
    .map(Json)
}
pub(super) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/data/personal/export", get(export_handler))
        .route("/api/v1/data/personal/preview", post(preview_handler))
        .route("/api/v1/data/personal/import", post(import_handler))
}

#[cfg(test)]
mod tests;
