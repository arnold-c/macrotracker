//! Recovery-only compatibility for older original-owner backups.
//! Personal import does not call this module; it accepts canonical history.
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub(super) fn repair_recovery_history(tables: &mut Map<String, Value>) {
    if !tables
        .get("goals")
        .and_then(Value::as_array)
        .is_some_and(|goals| {
            goals.iter().any(|row| {
                !row.as_object()
                    .is_some_and(|row| row.contains_key("superseded"))
            })
        })
    {
        return;
    }
    let mut first: BTreeMap<String, String> = BTreeMap::new();
    for table in ["log_entries", "weigh_ins", "logged_days"] {
        for row in tables
            .get(table)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !row.get("deleted_at").is_none_or(Value::is_null) {
                continue;
            }
            if let (Some(owner), Some(day)) = (row["user_id"].as_str(), row["local_date"].as_str())
            {
                let earliest = first.entry(owner.into()).or_insert_with(|| day.into());
                if day < earliest.as_str() {
                    *earliest = day.into();
                }
            }
        }
    }
    let mut successors: BTreeMap<(String, String), usize> = BTreeMap::new();
    for row in tables
        .get("goals")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if !row.get("deleted_at").is_none_or(Value::is_null) {
            continue;
        }
        if let (Some(owner), Some(start)) = (row["user_id"].as_str(), row["started_on"].as_str()) {
            if row["ended_on"].is_null() || row["ended_on"].as_str().is_some_and(|end| end >= start)
            {
                *successors.entry((owner.into(), start.into())).or_default() += 1;
            }
        }
    }
    if let Some(goals) = tables.get_mut("goals").and_then(Value::as_array_mut) {
        for row in goals.iter_mut().filter_map(Value::as_object_mut) {
            // Explicit metadata means this is already canonical. Never disguise
            // newly corrupted dates as a legacy repair.
            if row.contains_key("superseded") {
                continue;
            }
            let owner = row
                .get("user_id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let start = row.get("started_on").and_then(Value::as_str);
            let end = row.get("ended_on").and_then(Value::as_str);
            let itself = row.get("deleted_at").is_none_or(Value::is_null)
                && start.is_some_and(|start| end.is_none_or(|end| end >= start));
            let count = successors
                .get(&(owner.into(), start.unwrap_or_default().into()))
                .copied()
                .unwrap_or_default();
            let (start, end, superseded) = tracker_db::program_history::repair_legacy_interval(
                start,
                end,
                first.get(owner).map(String::as_str),
                count > usize::from(itself),
            );
            row.insert("started_on".into(), start.into());
            row.insert("ended_on".into(), end.into());
            row.insert("superseded".into(), i64::from(superseded).into());
        }
    }
}
