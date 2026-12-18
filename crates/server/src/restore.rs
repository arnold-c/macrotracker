//! Restore a table-oriented user backup, merging with existing data.
//!
//! Every backup row is classified against the database:
//! - *new*: nothing matches, so it is inserted;
//! - *identical*: a matching row has the same content, so it is skipped;
//! - *conflict*: a matching row has different content. The user must choose
//!   to keep the existing row or replace it with the backup's before any
//!   restore is applied.
//!
//! Rows match by primary key or by a natural key (for example a food's
//! source and source id), because re-importing MacroFactor data creates rows
//! with fresh ids. Ids of matched rows are remapped for their child rows.

use crate::AppState;
mod portable;
mod program_history;

use crate::Owner;
use axum::{Json, Router, extract::DefaultBodyLimit, http::StatusCode, routing::post};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tracker_db::rusqlite::{
    Connection, TransactionBehavior, params_from_iter, types::Value as SqlValue,
};

// Diary entries snapshot ~55 nutrient rows each, so years of history reach
// hundreds of thousands of rows and tens of megabytes of JSON.
pub(crate) const MAX_BACKUP: usize = 512 * 1024 * 1024;
const MAX_ROWS: usize = 5_000_000;
/// Conflicts beyond this are counted but not listed; use a bulk choice.
const MAX_LISTED_CONFLICTS: usize = 500;
pub(crate) const FORMAT: &str = "macro-tracker-user-backup-v1";
/// Written before the Macro Tracker rename; the contents are identical, so
/// these files still restore.
const LEGACY_FORMAT: &str = "fitness-tracker-user-backup-v1";
/// Columns that differ between otherwise identical rows.
const VOLATILE: &[&str] = &["seq", "created_at", "updated_at", "id"];

struct Spec {
    table: &'static str,
    /// Primary key columns.
    pk: &'static [&'static str],
    /// Alternative identity. Empty when the primary key is the identity.
    natural: &'static [&'static str],
    /// A NULL in `natural` means "no natural identity" rather than a match.
    null_disables_natural: bool,
    /// Foreign keys to other backed-up tables: (column, parent table).
    fks: &'static [(&'static str, &'static str)],
}

const fn spec(
    table: &'static str,
    pk: &'static [&'static str],
    natural: &'static [&'static str],
    null_disables_natural: bool,
    fks: &'static [(&'static str, &'static str)],
) -> Spec {
    Spec {
        table,
        pk,
        natural,
        null_disables_natural,
        fks,
    }
}

// Parent rows precede their dependents. Only these tables may be restored.
const SPECS: &[Spec] = &[
    spec("preferences", &["user_id"], &[], false, &[]),
    spec("default_program_priors", &["user_id"], &[], false, &[]),
    spec("profiles", &["user_id"], &[], false, &[]),
    spec(
        "weigh_ins",
        &["id"],
        &["user_id", "measured_at", "time_zone"],
        false,
        &[],
    ),
    spec("logged_days", &["user_id", "local_date"], &[], false, &[]),
    spec("goals", &["id"], &["user_id", "started_on"], false, &[]),
    spec(
        "targets",
        &["id"],
        &["user_id", "goal_id", "week_start"],
        false,
        &[("goal_id", "goals")],
    ),
    spec(
        "historical_targets",
        &["user_id", "program_date", "weekday"],
        &[],
        false,
        &[],
    ),
    spec(
        "reference_expenditure",
        &["user_id", "local_date"],
        &[],
        false,
        &[],
    ),
    spec("foods", &["id"], &["source", "source_id"], true, &[]),
    spec(
        "food_nutrients",
        &["food_id", "nutrient_key"],
        &[],
        false,
        &[("food_id", "foods")],
    ),
    spec(
        "portions",
        &["id"],
        &["food_id", "name", "grams"],
        false,
        &[("food_id", "foods")],
    ),
    spec(
        "barcodes",
        &["gtin", "food_id"],
        &[],
        false,
        &[("food_id", "foods")],
    ),
    spec(
        "recipes",
        &["id"],
        &["food_id"],
        false,
        &[("food_id", "foods"), ("original_recipe_food_id", "foods")],
    ),
    spec(
        "library_imports",
        &["id"],
        &["user_id", "category", "name"],
        false,
        &[("food_id", "foods")],
    ),
    spec(
        "recipe_ingredients",
        &["id"],
        &["recipe_id", "position"],
        false,
        &[("recipe_id", "recipes"), ("food_id", "foods")],
    ),
    spec(
        "favorite_foods",
        &["user_id", "food_id"],
        &[],
        false,
        &[("food_id", "foods")],
    ),
    spec(
        "hidden_search_foods",
        &["user_id", "food_id"],
        &[],
        false,
        &[("food_id", "foods")],
    ),
    spec(
        "log_entries",
        &["id"],
        &["user_id", "import_key"],
        true,
        &[("food_id", "foods"), ("portion_id", "portions")],
    ),
    spec(
        "log_nutrients",
        &["entry_id", "nutrient_key"],
        &[],
        false,
        &[("entry_id", "log_entries")],
    ),
];
use crate::personal_data::OWNER_TABLES;

#[cfg(test)]
#[test]
fn recovery_specs_cover_all_classified_personal_tables_without_instance_tables() {
    let expected: BTreeSet<&str> = OWNER_TABLES
        .iter()
        .chain(crate::personal_data::FOOD_CHILDREN)
        .copied()
        .chain(["recipe_ingredients", "log_nutrients"])
        .collect();
    let actual: BTreeSet<&str> = SPECS.iter().map(|spec| spec.table).collect();
    assert_eq!(actual, expected);
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Choice {
    Keep,
    Replace,
}

#[derive(Deserialize, Default)]
pub(crate) struct Resolutions {
    /// Applies to every conflict without an entry in `choices`.
    default: Option<Choice>,
    #[serde(default)]
    choices: HashMap<String, Choice>,
}

impl Resolutions {
    fn choice(&self, conflict: &str) -> Option<Choice> {
        self.choices.get(conflict).copied().or(self.default)
    }
}

#[derive(Serialize, Default)]
struct TableStats {
    new: usize,
    identical: usize,
    replaced: usize,
    kept: usize,
    skipped: usize,
}

#[derive(Serialize)]
struct Conflict {
    id: String,
    table: &'static str,
    label: String,
    /// Existing rows owned by someone else, or colliding by id only, can only be kept.
    replaceable: bool,
    differing: Vec<String>,
    existing: Map<String, Value>,
    incoming: Map<String, Value>,
}

#[derive(Serialize, Default)]
pub(crate) struct Report {
    tables: BTreeMap<&'static str, TableStats>,
    conflicts: Vec<Conflict>,
    conflict_total: usize,
    unresolved: usize,
}

impl Report {
    /// Rows written (or, for a preview, that would be written).
    pub(crate) fn changed(&self) -> usize {
        self.tables.values().map(|t| t.new + t.replaced).sum()
    }
}

#[derive(Deserialize)]
struct PreviewRequest {
    backup: Value,
}

#[derive(Deserialize)]
struct RestoreRequest {
    backup: Value,
    confirmation: String,
    #[serde(default)]
    resolutions: Resolutions,
}

#[derive(Serialize)]
struct RestoreResult {
    rows: usize,
    report: Report,
}

fn rows<'a>(tables: &'a Map<String, Value>, name: &str) -> Result<&'a Vec<Value>, String> {
    tables
        .get(name)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("Missing or invalid table: {name}"))
}

/// Whether `tag` names the original-owner recovery format, old or new.
fn is_user_backup(tag: Option<&str>) -> bool {
    matches!(tag, Some(FORMAT | LEGACY_FORMAT))
}

fn validate(conn: &Connection, backup: &Value, user_id: &str) -> Result<(), String> {
    if !is_user_backup(backup.get("format").and_then(Value::as_str)) {
        return Err("Unsupported backup format".into());
    }
    // Backups cannot be reassigned to another user without rewriting every
    // ownership and reference. Require the original identity instead.
    if backup.get("user_id").and_then(Value::as_str) != Some(user_id) {
        return Err("Backup belongs to a different user".into());
    }
    let tables = backup
        .get("tables")
        .and_then(Value::as_object)
        .ok_or("Missing tables")?;
    if tables.len() != SPECS.len()
        || tables
            .keys()
            .any(|name| !SPECS.iter().any(|s| s.table == name))
    {
        return Err("Unexpected backup tables".into());
    }
    let backed_up_foods: BTreeSet<_> = rows(tables, "foods")?
        .iter()
        .filter_map(|food| food.get("id").and_then(Value::as_str))
        .collect();
    let parent_ids: BTreeMap<&str, BTreeSet<&str>> = SPECS
        .iter()
        .filter(|s| s.pk == ["id"])
        .map(|s| {
            rows(tables, s.table).map(|rs| {
                (
                    s.table,
                    rs.iter()
                        .filter_map(|r| r.get("id").and_then(Value::as_str))
                        .collect(),
                )
            })
        })
        .collect::<Result<_, _>>()?;
    let mut count = 0;
    for spec in SPECS {
        let table = spec.table;
        let statement = conn
            .prepare(&format!("SELECT * FROM {table} LIMIT 0"))
            .map_err(|e| e.to_string())?;
        let columns: BTreeSet<_> = statement
            .column_names()
            .iter()
            .map(|s| s.to_string())
            .collect();
        let rows = rows(tables, table)?;
        count += rows.len();
        if count > MAX_ROWS {
            return Err(format!("Backup has more than {MAX_ROWS} rows"));
        }
        for row in rows {
            let object = row
                .as_object()
                .ok_or_else(|| format!("Invalid {table} row"))?;
            if object.keys().collect::<BTreeSet<_>>() != columns.iter().collect::<BTreeSet<_>>() {
                return Err(format!("Backup schema mismatch in {table}"));
            }
            let shared_food = table == "foods"
                && object.get("user_id").is_some_and(Value::is_null)
                && matches!(
                    object.get("source").and_then(Value::as_str),
                    Some("cnf" | "usda" | "off")
                );
            if OWNER_TABLES.contains(&table)
                && !shared_food
                && object.get("user_id").and_then(Value::as_str) != Some(user_id)
            {
                return Err(format!("Unexpected owner in {table}"));
            }
            if matches!(table, "food_nutrients" | "portions" | "barcodes")
                && !object
                    .get("food_id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| backed_up_foods.contains(id))
            {
                return Err(format!("Missing backed-up food for {table}"));
            }
            if spec.pk == ["id"]
                && !object
                    .get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| !id.is_empty())
            {
                return Err(format!("Missing text ID in {table}"));
            }
            for (column, parent) in spec.fks {
                if let Some(id) = object.get(*column).and_then(Value::as_str) {
                    if !parent_ids.get(parent).is_some_and(|ids| ids.contains(id))
                        && !authorized_reference(conn, parent, id, user_id)?
                    {
                        return Err(format!(
                            "Missing or unauthorized {parent} dependency in {table}"
                        ));
                    }
                }
            }
            if object
                .values()
                .any(|value| !value.is_null() && !value.is_string() && !value.is_number())
            {
                return Err(format!("Invalid value in {table}"));
            }
        }
    }
    Ok(())
}

/// Old recovery files may omit shared catalogue rows. Existing references
/// must still belong to this owner or the shared catalogue, never another user.
fn authorized_reference(
    conn: &Connection,
    parent: &str,
    id: &str,
    owner: &str,
) -> Result<bool, String> {
    let sql = match parent {
        "foods" => {
            "SELECT EXISTS(SELECT 1 FROM foods WHERE id=?1 AND (user_id IS NULL OR user_id=?2))"
        }
        "portions" => {
            "SELECT EXISTS(SELECT 1 FROM portions p JOIN foods f ON f.id=p.food_id WHERE p.id=?1 AND (f.user_id IS NULL OR f.user_id=?2))"
        }
        "recipes" => "SELECT EXISTS(SELECT 1 FROM recipes WHERE id=?1 AND user_id=?2)",
        "goals" => "SELECT EXISTS(SELECT 1 FROM goals WHERE id=?1 AND user_id=?2)",
        "log_entries" => "SELECT EXISTS(SELECT 1 FROM log_entries WHERE id=?1 AND user_id=?2)",
        _ => return Err("Unsupported dependency".into()),
    };
    conn.query_row(sql, tracker_db::rusqlite::params![id, owner], |r| r.get(0))
        .map_err(|e| e.to_string())
}

fn sql_value(value: &Value) -> Result<SqlValue, String> {
    match value {
        Value::Null => Ok(SqlValue::Null),
        Value::String(s) => Ok(SqlValue::Text(s.clone())),
        Value::Number(n) => n
            .as_i64()
            .map(SqlValue::Integer)
            .or_else(|| n.as_f64().filter(|n| n.is_finite()).map(SqlValue::Real))
            .ok_or("Invalid numeric value".into()),
        _ => Err("Invalid SQL value".into()),
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (
                x.as_f64().unwrap_or(f64::NAN),
                y.as_f64().unwrap_or(f64::NAN),
            );
            (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0)
        }
        _ => a == b,
    }
}

fn differences(incoming: &Map<String, Value>, existing: &Map<String, Value>) -> Vec<String> {
    incoming
        .iter()
        .filter(|(column, _)| !VOLATILE.contains(&column.as_str()))
        .filter(|(column, value)| !same(value, existing.get(*column).unwrap_or(&Value::Null)))
        .map(|(column, _)| column.clone())
        .collect()
}

/// Find the row (if any) with these column values. `IS` compares NULLs.
fn lookup(
    conn: &Connection,
    table: &str,
    columns: &[&str],
    row: &Map<String, Value>,
) -> Result<Option<Map<String, Value>>, String> {
    let values: Vec<SqlValue> = columns
        .iter()
        .map(|column| sql_value(row.get(*column).unwrap_or(&Value::Null)))
        .collect::<Result<_, _>>()?;
    let clause = columns
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{c} IS ?{}", i + 1))
        .collect::<Vec<_>>()
        .join(" AND ");
    let mut statement = conn
        .prepare_cached(&format!("SELECT * FROM {table} WHERE {clause} LIMIT 1"))
        .map_err(|e| e.to_string())?;
    let names: Vec<String> = statement
        .column_names()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut found = statement
        .query(params_from_iter(values))
        .map_err(|e| e.to_string())?;
    match found.next().map_err(|e| e.to_string())? {
        Some(row) => crate::personal_export::row_to_object(row, &names)
            .map(Some)
            .map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// Undated configurations have no interval; superseded versions keep their IDs.
fn undated_configuration(row: &Map<String, Value>) -> bool {
    row.get("started_on").is_none_or(Value::is_null)
}

/// The existing row that is the same logical row as `row`: the one with
/// the same natural key, else the one with the same primary key.
fn find(
    conn: &Connection,
    spec: &Spec,
    row: &Map<String, Value>,
) -> Result<Option<Map<String, Value>>, String> {
    let has_null = |columns: &[&str]| {
        columns
            .iter()
            .any(|c| row.get(*c).is_none_or(Value::is_null))
    };
    if spec.table == "goals" {
        if row.get("superseded").and_then(Value::as_i64) == Some(1)
            || row.get("deleted_at").is_some_and(|v| !v.is_null())
        {
            return lookup(conn, spec.table, spec.pk, row);
        }
        if !undated_configuration(row) {
            if let Some(existing) = lookup(
                conn,
                spec.table,
                &["user_id", "started_on", "deleted_at"],
                row,
            )? {
                return Ok(Some(existing));
            }
        } else {
            // Only a pending configuration has a singleton null-date key.
            // Superseded versions above always retain their primary identity.
            if let Some(existing) = lookup(
                conn,
                spec.table,
                &[
                    "user_id",
                    "started_on",
                    "ended_on",
                    "deleted_at",
                    "superseded",
                ],
                row,
            )? {
                return Ok(Some(existing));
            }
        }
    } else if !spec.natural.is_empty() && !(spec.null_disables_natural && has_null(spec.natural)) {
        if let Some(existing) = lookup(conn, spec.table, spec.natural, row)? {
            return Ok(Some(existing));
        }
    }
    if has_null(spec.pk) {
        return Ok(None);
    }
    lookup(conn, spec.table, spec.pk, row)
}

fn insert(conn: &Connection, table: &str, row: &Map<String, Value>) -> Result<(), String> {
    // SQLite's integer primary key for foods is an internal FTS rowid. Let
    // SQLite allocate it so restoring into a catalogued DB cannot collide.
    let columns: Vec<_> = row.keys().filter(|c| c.as_str() != "seq").collect();
    let values: Vec<_> = columns
        .iter()
        .map(|c| sql_value(&row[c.as_str()]))
        .collect::<Result<_, _>>()?;
    let sql = format!(
        "INSERT INTO {table} ({}) VALUES ({})",
        columns
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(","),
        vec!["?"; columns.len()].join(",")
    );
    conn.prepare_cached(&sql)
        .and_then(|mut s| s.execute(params_from_iter(values)))
        .map(|_| ())
        .map_err(|e| format!("Cannot restore {table}: {e}"))
}

fn replace(
    conn: &Connection,
    spec: &Spec,
    incoming: &Map<String, Value>,
    existing: &Map<String, Value>,
) -> Result<(), String> {
    let columns: Vec<_> = incoming
        .keys()
        .filter(|c| !spec.pk.contains(&c.as_str()) && !matches!(c.as_str(), "seq" | "created_at"))
        .collect();
    if columns.is_empty() {
        return Ok(());
    }
    let mut values: Vec<SqlValue> = columns
        .iter()
        .map(|c| sql_value(&incoming[c.as_str()]))
        .collect::<Result<_, _>>()?;
    for key in spec.pk {
        values.push(sql_value(existing.get(*key).unwrap_or(&Value::Null))?);
    }
    let set = columns
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{c}=?{}", i + 1))
        .collect::<Vec<_>>()
        .join(",");
    let filter = spec
        .pk
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{c}=?{}", columns.len() + i + 1))
        .collect::<Vec<_>>()
        .join(" AND ");
    conn.prepare_cached(&format!("UPDATE {} SET {set} WHERE {filter}", spec.table))
        .and_then(|mut s| s.execute(params_from_iter(values)))
        .map(|_| ())
        .map_err(|e| format!("Cannot replace {}: {e}", spec.table))
}

fn label(spec: &Spec, row: &Map<String, Value>) -> String {
    let text = |value: &Value| match value {
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        other => other.to_string(),
    };
    if let Some(name) = row.get("name") {
        return format!("{} · {}", spec.table, text(name));
    }
    let key = if spec.natural.is_empty() {
        spec.pk
    } else {
        spec.natural
    };
    let parts: Vec<_> = key
        .iter()
        .filter(|c| **c != "user_id")
        .map(|c| text(row.get(*c).unwrap_or(&Value::Null)))
        .collect();
    format!("{} · {}", spec.table, parts.join(" · "))
}

/// Child catalogue tables have no user_id; ownership comes from their food.
fn row_ownership(
    conn: &Connection,
    spec: &Spec,
    row: &Map<String, Value>,
    user_id: &str,
) -> Result<(bool, bool), String> {
    if matches!(spec.table, "food_nutrients" | "portions" | "barcodes") {
        let food_id = row
            .get("food_id")
            .and_then(Value::as_str)
            .ok_or("Missing food ID")?;
        let owner: Option<String> = conn
            .query_row("SELECT user_id FROM foods WHERE id=?1", [food_id], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;
        return Ok((owner.as_deref() == Some(user_id), owner.is_none()));
    }
    let private_parent = match spec.table {
        "recipe_ingredients" => Some(("recipes", "recipe_id")),
        "log_nutrients" => Some(("log_entries", "entry_id")),
        _ => None,
    };
    if let Some((table, column)) = private_parent {
        let id = row
            .get(column)
            .and_then(Value::as_str)
            .ok_or("Missing parent ID")?;
        let owner: String = conn
            .query_row(
                &format!("SELECT user_id FROM {table} WHERE id=?1"),
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        return Ok((owner == user_id, false));
    }
    Ok(match row.get("user_id") {
        None => (true, false),
        Some(Value::Null) => (false, true),
        Some(owner) => (owner.as_str() == Some(user_id), false),
    })
}

/// Classify every backup row and, when `apply` is set, write the result.
/// Callers wrap this in a transaction; a preview never writes.
fn process(
    conn: &Connection,
    user_id: &str,
    tables: &Map<String, Value>,
    resolutions: &Resolutions,
    apply: bool,
) -> Result<Report, String> {
    // (parent table, backup id) -> id in this database; None when the row
    // was skipped, so its children must be skipped too.
    let mut remap: HashMap<(&'static str, String), Option<String>> = HashMap::new();
    let mut report = Report::default();
    for spec in SPECS {
        let has_id = spec.pk == ["id"];
        let mut stats = TableStats::default();
        let mut goal_writes = Vec::new();
        for (index, source) in rows(tables, spec.table)?.iter().enumerate() {
            let source = source.as_object().ok_or("Invalid row")?;
            let old_id = has_id.then(|| source["id"].as_str().unwrap_or_default().to_owned());
            let mut incoming = source.clone();
            let mut orphaned = false;
            for (column, parent) in spec.fks {
                let Some(Value::String(old)) = source.get(*column) else {
                    continue;
                };
                match remap.get(&(*parent, old.clone())) {
                    Some(Some(new)) => {
                        incoming.insert((*column).into(), new.clone().into());
                    }
                    Some(None) => orphaned = true,
                    None => {}
                }
            }
            let mut map_id = |new: Option<String>| {
                if let Some(old) = &old_id {
                    remap.insert((spec.table, old.clone()), new);
                }
            };
            if orphaned {
                stats.skipped += 1;
                map_id(None);
                continue;
            }
            match find(conn, spec, &incoming)? {
                None => {
                    stats.new += 1;
                    if apply {
                        if spec.table == "goals" {
                            goal_writes.push((incoming.clone(), None));
                        } else {
                            insert(conn, spec.table, &incoming)?;
                        }
                    }
                }
                Some(existing) => {
                    // Other users' rows are never modified or attached to.
                    // Shared catalogue rows are immutable restore targets.
                    let (owned, shared) = row_ownership(conn, spec, &existing, user_id)?;
                    // Shared catalogue matches remain valid references, even
                    // when a newer catalogue differs. They cannot be replaced.
                    let same_parent = existing.get("food_id") == incoming.get("food_id");
                    let incoming_shared = incoming
                        .get("user_id")
                        .map_or(shared && same_parent, Value::is_null);
                    map_id(if owned || (shared && incoming_shared && same_parent) {
                        existing
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    } else {
                        None
                    });
                    let differing = differences(&incoming, &existing);
                    if differing.is_empty() {
                        stats.identical += 1;
                        continue;
                    }
                    let id = format!("{}:{index}", spec.table);
                    let choice = resolutions.choice(&id);
                    if choice.is_none() {
                        report.unresolved += 1;
                    }
                    // A bulk "use backup" decision cannot overwrite rows
                    // outside this user's ownership; those stay untouched.
                    if choice == Some(Choice::Replace) && owned {
                        stats.replaced += 1;
                        if apply {
                            if spec.table == "goals" {
                                let mut planned = incoming.clone();
                                planned.entry("deleted_at").or_insert_with(|| {
                                    existing.get("deleted_at").cloned().unwrap_or(Value::Null)
                                });
                                goal_writes.push((planned, Some(existing.clone())));
                            } else {
                                replace(conn, spec, &incoming, &existing)?;
                            }
                        }
                    } else {
                        stats.kept += 1;
                    }
                    add_conflict(
                        &mut report,
                        Conflict {
                            label: label(spec, &incoming),
                            id,
                            table: spec.table,
                            replaceable: owned,
                            differing: if !owned && !shared {
                                vec!["ownership".into()]
                            } else {
                                differing
                            },
                            existing: if !owned && !shared {
                                Map::new()
                            } else {
                                existing
                            },
                            incoming,
                        },
                    );
                }
            }
        }
        // Date-boundary replacements must be simultaneous logically. Hide only
        // reviewed replacement rows within this transaction, then restore each
        // final row under the DB interval guards. No reader sees the staging;
        // any failed write rolls everything back, including child references.
        for (_, existing) in &goal_writes {
            if let Some(existing) = existing {
                conn.execute(
                    "UPDATE goals SET deleted_at='restore-staging' WHERE id=?1 AND user_id=?2",
                    tracker_db::rusqlite::params![existing["id"].as_str(), user_id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        for (incoming, existing) in goal_writes {
            match existing {
                Some(existing) => replace(conn, spec, &incoming, &existing)?,
                None => insert(conn, spec.table, &incoming)?,
            }
        }
        report.tables.insert(spec.table, stats);
    }
    Ok(report)
}

fn add_conflict(report: &mut Report, conflict: Conflict) {
    report.conflict_total += 1;
    if report.conflicts.len() < MAX_LISTED_CONFLICTS {
        report.conflicts.push(conflict);
    }
}

const CHECK_IN_DECISION_COLUMNS: [&str; 10] = [
    "decision",
    "decided_on",
    "suggested_calories",
    "suggested_protein_g",
    "suggested_fat_g",
    "suggested_carbohydrate_g",
    "previous_calories",
    "previous_protein_g",
    "previous_fat_g",
    "previous_carbohydrate_g",
];

/// Additive defaults only: never repair personal program dates or versions.
fn with_additive_defaults(backup: &Value) -> Value {
    let mut normalized = backup.clone();
    if let Some(tables) = normalized.get_mut("tables").and_then(Value::as_object_mut) {
        for table in ["favorite_foods", "hidden_search_foods", "library_imports"] {
            tables.entry(table).or_insert_with(|| Value::Array(vec![]));
        }
        // Backups before shared colour schemes have none.
        if let Some(preferences) = tables.get_mut("preferences").and_then(Value::as_array_mut) {
            for row in preferences.iter_mut().filter_map(Value::as_object_mut) {
                row.entry("colour_schemes").or_insert(Value::Null);
            }
        }
        // Earlier check-ins have no recorded decision.
        if let Some(targets) = tables.get_mut("targets").and_then(Value::as_array_mut) {
            for target in targets.iter_mut().filter_map(Value::as_object_mut) {
                for column in CHECK_IN_DECISION_COLUMNS {
                    target.entry(column).or_insert(Value::Null);
                }
            }
        }
        if let Some(foods) = tables.get_mut("foods").and_then(Value::as_array_mut) {
            for food in foods {
                if let Some(food) = food.as_object_mut() {
                    let hidden = food.get("source").and_then(Value::as_str) == Some("import")
                        && food.get("source_id").is_some_and(Value::is_null)
                        && food
                            .get("name")
                            .and_then(Value::as_str)
                            .is_some_and(|name| name.starts_with("Exported nutrient snapshot:"));
                    food.entry("library_hidden")
                        .or_insert(Value::from(i64::from(hidden)));
                    food.entry("portion_reference").or_insert(Value::Null);
                }
            }
        }
        let snapshots: BTreeSet<String> = tables
            .get("foods")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|food| food.get("library_hidden").and_then(Value::as_i64) == Some(1))
            .filter_map(|food| food.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect();
        let exported_recipes: BTreeSet<String> = tables
            .get("recipe_ingredients")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|item| {
                item.get("deleted_at").is_some_and(Value::is_null)
                    && item
                        .get("food_id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| snapshots.contains(id))
            })
            .filter_map(|item| {
                item.get("recipe_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .collect();
        if let Some(recipes) = tables.get_mut("recipes").and_then(Value::as_array_mut) {
            for recipe in recipes {
                if let Some(recipe) = recipe.as_object_mut() {
                    let basis = if recipe
                        .get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| exported_recipes.contains(id))
                    {
                        "exported"
                    } else {
                        "ingredients"
                    };
                    recipe
                        .entry("nutrition_basis")
                        .or_insert(Value::from(basis));
                    for column in [
                        "item_label",
                        "item_count",
                        "import_source",
                        "reference_url",
                        "original_recipe_food_id",
                    ] {
                        recipe.entry(column).or_insert(Value::Null);
                    }
                }
            }
        }
        if let Some(ingredients) = tables
            .get_mut("recipe_ingredients")
            .and_then(Value::as_array_mut)
        {
            for ingredient in ingredients {
                if let Some(ingredient) = ingredient.as_object_mut() {
                    ingredient.entry("source_text").or_insert(Value::from(""));
                    ingredient.entry("source_grams").or_insert(Value::Null);
                }
            }
        }
        if let Some(imports) = tables
            .get_mut("library_imports")
            .and_then(Value::as_array_mut)
        {
            for item in imports {
                if item.get("state").and_then(Value::as_str) == Some("running") {
                    item["state"] = Value::from("pending");
                }
            }
        }
    }
    normalized
}

/// Original-owner recovery alone supports older program-history metadata.
fn recovery_backup(backup: &Value) -> Value {
    let mut normalized = with_additive_defaults(backup);
    if let Some(tables) = normalized.get_mut("tables").and_then(Value::as_object_mut) {
        program_history::repair_recovery_history(tables);
    }
    normalized
}

/// Compare a recovery backup with the database without writing anything.
fn preview(conn: &mut Connection, user_id: &str, backup: &Value) -> Result<Report, String> {
    let backup = recovery_backup(backup);
    validate(conn, &backup, user_id)?;
    let tables = backup["tables"].as_object().ok_or("Missing tables")?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    process(&tx, user_id, tables, &Resolutions::default(), false)
}

/// Merge a backup. Fails, writing nothing, while any conflict is unresolved.
fn restore(
    conn: &mut Connection,
    user_id: &str,
    backup: &Value,
    resolutions: &Resolutions,
) -> Result<Report, String> {
    let backup = recovery_backup(backup);
    validate(conn, &backup, user_id)?;
    let tables = backup["tables"].as_object().ok_or("Missing tables")?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let report = reviewed_merge(&tx, user_id, tables, resolutions)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(report)
}

/// Reuse the recovery engine under the caller's authorization transaction.
pub(crate) fn preview_in_transaction(
    tx: &tracker_db::rusqlite::Transaction<'_>,
    user: &str,
    backup: &Value,
) -> Result<Report, String> {
    let backup = recovery_backup(backup);
    validate(tx, &backup, user)?;
    let tables = backup["tables"].as_object().ok_or("Missing tables")?;
    process(tx, user, tables, &Resolutions::default(), false)
}

/// The caller owns commit/rollback and must propagate merge failures. This
/// engine never commits an authorization transaction or swallows its errors.
pub(crate) fn restore_in_transaction(
    tx: &tracker_db::rusqlite::Transaction<'_>,
    user: &str,
    backup: &Value,
    resolutions: &Resolutions,
) -> Result<Report, String> {
    let backup = recovery_backup(backup);
    validate(tx, &backup, user)?;
    let tables = backup["tables"].as_object().ok_or("Missing tables")?;
    reviewed_merge(tx, user, tables, resolutions)
}

fn reviewed_merge(
    tx: &tracker_db::rusqlite::Transaction<'_>,
    user: &str,
    tables: &Map<String, Value>,
    resolutions: &Resolutions,
) -> Result<Report, String> {
    let check = process(tx, user, tables, resolutions, false)?;
    if check.unresolved > 0 {
        return Err(format!(
            "{} conflicts still need a decision",
            check.unresolved
        ));
    }
    process(tx, user, tables, resolutions, true)
}

/// Disaster recovery only: populate an empty database with the original owner.
/// Normal web restore continues to require an already-existing account.
pub(super) fn restore_fresh(conn: &mut Connection, backup: &Value) -> Result<String, String> {
    let user_id = backup
        .get("user_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or("Backup has no user ID")?
        .to_owned();
    let users: i64 = conn
        .query_row("SELECT count(*) FROM users", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if users != 0 {
        return Err("Disaster restore requires an empty database".into());
    }
    conn.execute("INSERT INTO users(id) VALUES (?1)", [&user_id])
        .map_err(|e| e.to_string())?;
    restore(conn, &user_id, backup, &Resolutions::default())?;
    Ok(user_id)
}

type ApiError = (StatusCode, String);

async fn blocking<T: Send + 'static>(
    state: Owner,
    work: impl FnOnce(&mut Connection, &str) -> Result<T, String> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || {
        let mut conn = tracker_db::open_existing(&state.database).map_err(|e| e.to_string())?;
        work(&mut conn, &state.user_id)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

async fn preview_handler(
    state: Owner,
    Json(request): Json<PreviewRequest>,
) -> Result<Json<Report>, ApiError> {
    blocking(state, move |conn, user| {
        preview(conn, user, &request.backup)
    })
    .await
    .map(Json)
}

async fn restore_handler(
    state: Owner,
    Json(request): Json<RestoreRequest>,
) -> Result<Json<RestoreResult>, ApiError> {
    if request.confirmation != "RESTORE" {
        return Err((StatusCode::BAD_REQUEST, "Type RESTORE to confirm".into()));
    }
    blocking(state, move |conn, user| {
        restore(conn, user, &request.backup, &request.resolutions)
    })
    .await
    .map(|report| {
        Json(RestoreResult {
            rows: report.changed(),
            report,
        })
    })
}

pub(super) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/data/restore/preview", post(preview_handler))
        .route("/api/v1/data/restore", post(restore_handler))
        .merge(portable::route())
        .layer(DefaultBodyLimit::max(MAX_BACKUP))
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
