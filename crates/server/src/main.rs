//! Food and diary API; every SQLite operation runs off the async executor.

use crate::request_context::no_content_or_not_found;
mod ai;
mod ai_debug;
mod ai_key;
mod ai_vault;
mod auth;
mod check_ins;
mod describe;
mod diary_recipes;
#[cfg(test)]
mod diary_recipes_tests;
mod food_classifier;
mod import;
mod label_scan;
mod library;
mod macro_reports;
mod maintenance;
mod off;
mod personal_data;
mod programs;
mod recipe_import;
mod request_context;
mod restore;
mod serving_lookup;
mod sharing;
use request_context::{Owner, reporting_today, utc_today};

use std::{
    net::SocketAddr,
    path::{Path as FilePath, PathBuf},
    process::Command,
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use tracker_db::{
    foods,
    rusqlite::{Connection, OptionalExtension},
};

#[derive(Clone)]
struct AppState {
    database: Arc<PathBuf>,
}

impl From<Owner> for AppState {
    fn from(owner: Owner) -> Self {
        Self {
            database: owner.database,
        }
    }
}

#[derive(Clone, Serialize)]
struct Food {
    id: String,
    name: String,
    brand: Option<String>,
    source: String,
}

impl From<foods::FoodSummary> for Food {
    fn from(food: foods::FoodSummary) -> Self {
        let name = display_name(&food.name, &food.source);
        Self {
            id: food.id,
            name,
            brand: food.brand,
            source: food.source,
        }
    }
}

/// Leave canonical names untouched; only format uppercase USDA display text.
fn display_name(name: &str, source: &str) -> String {
    if source != "usda"
        || !name.chars().any(char::is_alphabetic)
        || !name
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(|c| c.is_uppercase())
    {
        return name.into();
    }
    let mut start = true;
    let mut formatted = String::new();
    for c in name.chars() {
        if c.is_alphabetic() {
            if start {
                formatted.extend(c.to_uppercase());
            } else {
                formatted.extend(c.to_lowercase());
            }
            start = false;
        } else {
            formatted.push(c);
            if c.is_whitespace() || matches!(c, ',' | '-' | '/' | '(') {
                start = true;
            }
        }
    }
    formatted
}

#[derive(Serialize)]
struct SearchResponse {
    custom: Vec<Food>,
    common: Vec<Food>,
    branded: Vec<Food>,
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    limit: Option<usize>,
    sources: Option<String>,
    time: Option<String>,
    complete_macros: Option<bool>,
}

// Open one connection per blocking request; SQLite WAL allows concurrent
// readers while imports write. No connection crosses an async suspension.
async fn with_db<T: Send + 'static>(
    state: impl Into<AppState> + Send + 'static,
    query: impl FnOnce(&mut Connection) -> tracker_db::rusqlite::Result<T> + Send + 'static,
) -> Result<T, StatusCode> {
    let state = state.into();
    tokio::task::spawn_blocking(move || {
        let mut conn = tracker_db::open_existing(&state.database)?;
        query(&mut conn)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|err| match err {
        tracker_db::rusqlite::Error::QueryReturnedNoRows
        | tracker_db::rusqlite::Error::InvalidParameterName(_) => StatusCode::BAD_REQUEST,
        tracker_db::rusqlite::Error::SqliteFailure(ref failure, _)
            if failure.code == tracker_db::rusqlite::ErrorCode::ConstraintViolation =>
        {
            StatusCode::BAD_REQUEST
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })
}

async fn search(
    state: Owner,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>, StatusCode> {
    let minute = params
        .time
        .as_deref()
        .map(|time| tracker_db::diary::clock_minute(time).ok_or(StatusCode::BAD_REQUEST))
        .transpose()?;
    let limit = params.limit.unwrap_or(20).clamp(1, 50);
    let sources = params
        .sources
        .unwrap_or_else(|| "usda,cnf,off,custom,recipe,import".into());
    let selected: Vec<_> = sources.split(',').filter(|s| !s.is_empty()).collect();
    if selected
        .iter()
        .any(|source| !["custom", "recipe", "import", "usda", "cnf", "off"].contains(source))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let found = state
        .db(move |conn, user_id| {
            let mut groups = foods::SearchGroups::default();
            for source in sources.split(',').filter(|s| !s.is_empty()) {
                let found = foods::search_groups_for_logging(
                    conn,
                    user_id,
                    &params.q,
                    limit,
                    &[source],
                    minute,
                    params.complete_macros.unwrap_or(false),
                )?;
                groups.custom.extend(found.custom);
                groups.common.extend(found.common);
                groups.branded.extend(found.branded);
            }
            Ok(groups)
        })
        .await?;
    Ok(Json(SearchResponse {
        custom: found.custom.into_iter().map(Food::from).collect(),
        common: found.common.into_iter().map(Food::from).collect(),
        branded: found.branded.into_iter().map(Food::from).collect(),
    }))
}

async fn list_favorites(state: Owner) -> Result<Json<Vec<String>>, StatusCode> {
    Ok(Json(
        state
            .db(move |conn, user_id| foods::favorite_ids(conn, user_id))
            .await?,
    ))
}

async fn add_favorite(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    favorite(state, id, true).await
}
async fn remove_favorite(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    favorite(state, id, false).await
}
async fn favorite(state: Owner, id: String, value: bool) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| foods::set_favorite(conn, user_id, &id, value))
            .await?,
    )
}

async fn barcode(state: Owner, Path(code): Path<String>) -> Result<Json<Vec<Food>>, StatusCode> {
    let base_url = std::env::var("TRACKER_OFF_BASE_URL")
        .unwrap_or_else(|_| "https://world.openfoodfacts.org/api/v2/product".into());
    barcode_with_source(state, code, &base_url).await
}

async fn barcode_with_source(
    state: Owner,
    code: String,
    base_url: &str,
) -> Result<Json<Vec<Food>>, StatusCode> {
    let candidates = tracker_core::barcode::lookup_candidates(&code);
    if candidates.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let local_candidates = candidates.clone();
    let found = state
        .clone()
        .db(move |conn, user_id| {
            let mut result = Vec::new();
            for candidate in local_candidates {
                for food in foods::barcode_matches_for_user(conn, user_id, &candidate)? {
                    if !result
                        .iter()
                        .any(|existing: &foods::FoodSummary| existing.id == food.id)
                    {
                        result.push(food);
                    }
                }
            }
            result.sort_by_key(|food| match food.source.as_str() {
                "custom" => 0,
                "off" => 1,
                _ => 2,
            });
            Ok(result)
        })
        .await?;
    if !found.is_empty() {
        return Ok(Json(found.into_iter().map(Food::from).collect()));
    }
    let scanned: String = code.chars().filter(char::is_ascii_digit).collect();
    let Some(product) = off::lookup(&scanned, base_url)
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
    else {
        return Ok(Json(vec![]));
    };
    if !product
        .barcodes
        .iter()
        .any(|gtin| candidates.contains(gtin))
    {
        return Ok(Json(vec![]));
    }
    let found = state
        .db(move |conn, user_id| {
            let gtin = &product.barcodes[0];
            let inserted = foods::insert_food(conn, &product)?;
            if let Some(id) = inserted {
                Ok(vec![foods::FoodSummary {
                    id,
                    name: product.name,
                    brand: product.brand,
                    source: product.source.as_str().into(),
                }])
            } else {
                foods::barcode_matches_for_user(conn, user_id, gtin)
            }
        })
        .await?;
    Ok(Json(found.into_iter().map(Food::from).collect()))
}

#[derive(Serialize)]
struct Portion {
    id: String,
    name: String,
    grams: f64,
    is_label_serving: bool,
}

#[derive(Serialize)]
struct NutrientDefinition {
    key: &'static str,
    name: &'static str,
    unit: &'static str,
}

async fn nutrient_definitions() -> Json<Vec<NutrientDefinition>> {
    Json(
        tracker_core::nutrients::NUTRIENTS
            .iter()
            .map(|n| NutrientDefinition {
                key: n.key,
                name: n.name,
                unit: n.unit.symbol(),
            })
            .collect(),
    )
}

#[derive(Serialize)]
struct NutrientAmount {
    key: String,
    amount_per_100g: f64,
}

#[derive(Serialize)]
struct FoodDetail {
    portion_reference: Option<tracker_db::custom_foods::PortionReference>,
    name: String,
    brand: Option<String>,
    barcodes: Vec<String>,
    portions: Vec<Portion>,
    default_portion_id: String,
    default_quantity: f64,
    nutrients: Vec<NutrientAmount>,
}

#[derive(Deserialize)]
struct FoodDetailParams {
    time: Option<String>,
}

async fn food_detail(
    state: Owner,
    Path(id): Path<String>,
    Query(params): Query<FoodDetailParams>,
) -> Result<Json<FoodDetail>, StatusCode> {
    let minute = params
        .time
        .as_deref()
        .map(|time| tracker_db::diary::clock_minute(time).ok_or(StatusCode::BAD_REQUEST))
        .transpose()?;
    let detail = state
        .db(move |conn, user_id| {
            let Some(foods::DetailMetadata {
                name,
                brand,
                portion_reference: reference,
            }) = foods::detail_metadata(conn, user_id, &id)?
            else {
                return Ok(None);
            };
            let portion_reference = reference
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(|_| tracker_db::rusqlite::Error::InvalidQuery)?;
            let mut portions: Vec<_> = foods::portions(conn, &id)?
                .into_iter()
                .map(|p| Portion {
                    id: p.id,
                    name: p.name,
                    grams: p.grams,
                    is_label_serving: p.is_label_serving,
                })
                .collect();
            portions.push(Portion {
                id: foods::GRAMS_1_ID.into(),
                name: "1 g".into(),
                grams: 1.0,
                is_label_serving: false,
            });
            portions.push(Portion {
                id: foods::OUNCES_1_ID.into(),
                name: "1 oz".into(),
                grams: tracker_core::units::FoodUnit::Ounce
                    .to_grams(1.0, None)
                    .unwrap(),
                is_label_serving: false,
            });
            portions.push(Portion {
                id: foods::GRAMS_100_ID.into(),
                name: "100 g".into(),
                grams: 100.0,
                is_label_serving: false,
            });
            let nutrients = foods::nutrients(conn, &id)?
                .into_iter()
                .map(|(key, amount_per_100g)| NutrientAmount {
                    key,
                    amount_per_100g,
                })
                .collect();
            let usage = tracker_db::diary::last_used_at_time(conn, user_id, &id, minute)?;
            let default_portion_id = foods::default_portion_for_usage(
                conn,
                &id,
                usage.as_ref().map(|usage| usage.portion_id.as_str()),
            )?
            .map_or_else(|| foods::GRAMS_1_ID.into(), |p| p.id);
            let default_quantity = usage
                .filter(|usage| usage.portion_id == default_portion_id)
                .map_or(
                    if default_portion_id == foods::GRAMS_1_ID {
                        100.0
                    } else {
                        1.0
                    },
                    |usage| usage.quantity,
                );
            let barcodes = foods::barcodes(conn, &id)?;
            Ok(Some(FoodDetail {
                portion_reference,
                name,
                brand,
                barcodes,
                portions,
                default_portion_id,
                default_quantity,
                nutrients,
            }))
        })
        .await?;
    detail.map(Json).ok_or(StatusCode::NOT_FOUND)
}

/// Reject client dates that disagree with the timestamp and IANA zone.
/// The local date is fixed at entry time and never reinterpreted later.
fn valid_local_day(timestamp: &str, local_date: &str, zone: &str) -> bool {
    let Ok(instant) = DateTime::parse_from_rfc3339(timestamp) else {
        return false;
    };
    let Ok(day) = NaiveDate::parse_from_str(local_date, "%Y-%m-%d") else {
        return false;
    };
    let Ok(zone) = zone.parse::<chrono_tz::Tz>() else {
        return false;
    };
    instant.with_timezone(&zone).date_naive() == day
}

#[derive(Deserialize)]
struct NewDiaryEntry {
    food_id: String,
    portion_id: String,
    quantity: f64,
    eaten_at: String,
    local_date: String,
    time_zone: String,
}

#[derive(Serialize)]
struct CreatedEntry {
    id: String,
}

#[derive(Deserialize)]
struct DiaryParams {
    date: String,
    #[serde(default)]
    today: Option<String>,
}

async fn add_diary_entry(
    state: Owner,
    Json(entry): Json<NewDiaryEntry>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    if !entry.quantity.is_finite()
        || entry.quantity <= 0.0
        || !valid_local_day(&entry.eaten_at, &entry.local_date, &entry.time_zone)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = state
        .db(move |conn, user_id| {
            tracker_db::diary::add_entry(
                conn,
                &tracker_db::diary::NewEntry {
                    user_id: user_id,
                    food_id: &entry.food_id,
                    portion_id: &entry.portion_id,
                    quantity: entry.quantity,
                    eaten_at: &entry.eaten_at,
                    local_date: &entry.local_date,
                    time_zone: &entry.time_zone,
                },
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

async fn diary_for_day(
    state: Owner,
    Query(params): Query<DiaryParams>,
) -> Result<Json<Vec<tracker_db::diary::Entry>>, StatusCode> {
    let entries = state
        .db(move |conn, user_id| tracker_db::diary::entries_for_day(conn, user_id, &params.date))
        .await?;
    Ok(Json(entries))
}

#[derive(Deserialize)]
struct UsageParams {
    ids: String,
}

async fn food_usage(
    state: Owner,
    Query(params): Query<UsageParams>,
) -> Result<Json<std::collections::BTreeMap<String, Option<tracker_db::diary::LastUsed>>>, StatusCode>
{
    let ids: Vec<String> = params.ids.split(',').map(str::to_owned).collect();
    if ids.len() > 500 || ids.iter().any(|id| id.is_empty() || id.len() > 100) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(Json(
        state
            .db(move |conn, user_id| {
                ids.into_iter()
                    .map(|id| {
                        tracker_db::diary::last_used(conn, user_id, &id).map(|usage| (id, usage))
                    })
                    .collect()
            })
            .await?,
    ))
}

async fn diary_dates(state: Owner) -> Result<Json<Vec<String>>, StatusCode> {
    Ok(Json(
        state
            .db(move |conn, user_id| tracker_db::diary::dates(conn, user_id, None))
            .await?,
    ))
}

#[derive(Deserialize)]
struct BalanceParams {
    from: String,
    to: String,
    #[serde(default)]
    today: Option<String>,
}

#[derive(Serialize)]
struct DayBalance {
    date: String,
    /// Absent when the day is marked incomplete or an entry lacks energy.
    intake_kcal: Option<f64>,
    /// Absent when no target applies to the day.
    target_kcal: Option<f64>,
}

const MAX_BALANCE_DAYS: i64 = 100;

/// Intake against the calorie target for each logged day in `from..=to`.
async fn diary_balance(
    state: Owner,
    Query(params): Query<BalanceParams>,
) -> Result<Json<Vec<DayBalance>>, StatusCode> {
    let parse =
        |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST);
    let (from, to) = (parse(&params.from)?, parse(&params.to)?);
    if to < from || (to - from).num_days() > MAX_BALANCE_DAYS {
        return Err(StatusCode::BAD_REQUEST);
    }
    let today = reporting_today(params.today)?;
    Ok(Json(
        state
            .db(move |conn, user_id| {
                let dates = tracker_db::diary::dates(
                    conn,
                    user_id,
                    Some((&from.to_string(), &to.to_string())),
                )?;
                dates
                    .into_iter()
                    .map(|date| {
                        let day = NaiveDate::parse_from_str(&date, "%Y-%m-%d").unwrap_or(from);
                        let summary =
                            tracker_db::summary::for_day_at(conn, user_id, &date, &today)?;
                        let intake_kcal = (!summary.incomplete)
                            .then(|| {
                                summary
                                    .nutrients
                                    .iter()
                                    .find(|(key, _)| key == "energy")
                                    .map(|(_, kcal)| *kcal)
                            })
                            .flatten();
                        let target_kcal =
                            target_for_day_at(conn, user_id, day, &today)?.map(|t| t.calories);
                        Ok(DayBalance {
                            date,
                            intake_kcal,
                            target_kcal,
                        })
                    })
                    .collect()
            })
            .await?,
    ))
}

#[derive(Deserialize)]
struct DiaryAmount {
    portion_id: String,
    quantity: f64,
    food_id: Option<String>,
}

async fn update_diary_amount(
    state: Owner,
    Path(id): Path<String>,
    Json(amount): Json<DiaryAmount>,
) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| {
                if let Some(food_id) = amount.food_id {
                    tracker_db::diary::replace_food(
                        conn,
                        user_id,
                        &id,
                        &food_id,
                        &amount.portion_id,
                        amount.quantity,
                    )
                } else {
                    tracker_db::diary::update_amount(
                        conn,
                        user_id,
                        &id,
                        &amount.portion_id,
                        amount.quantity,
                    )
                }
            })
            .await?,
    )
}

#[derive(Deserialize)]
struct DiaryTransfer {
    ids: Vec<String>,
    eaten_at: String,
    eaten_ats: Option<Vec<String>>,
    local_date: String,
    time_zone: String,
    copy: bool,
}

async fn transfer_diary_entries(
    state: Owner,
    Json(transfer): Json<DiaryTransfer>,
) -> Result<StatusCode, StatusCode> {
    let eaten_ats = transfer
        .eaten_ats
        .unwrap_or_else(|| vec![transfer.eaten_at; transfer.ids.len()]);
    if transfer.ids.is_empty()
        || transfer.ids.len() > 500
        || eaten_ats.len() != transfer.ids.len()
        || !eaten_ats
            .iter()
            .all(|when| valid_local_day(when, &transfer.local_date, &transfer.time_zone))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    no_content_or_not_found(
        state
            .db(move |conn, user_id| {
                tracker_db::diary::transfer_entries_at(
                    conn,
                    user_id,
                    &transfer.ids,
                    &eaten_ats,
                    &transfer.local_date,
                    &transfer.time_zone,
                    transfer.copy,
                )
            })
            .await?,
    )
}

async fn delete_diary_entry(
    state: Owner,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| tracker_db::diary::delete_entry(conn, user_id, &id))
            .await?,
    )
}

#[derive(Deserialize)]
struct NewWeight {
    measured_at: String,
    local_date: String,
    time_zone: String,
    kg: f64,
}

impl NewWeight {
    fn validate(&self) -> Result<(), StatusCode> {
        if !self.kg.is_finite()
            || self.kg <= 0.0
            || !valid_local_day(&self.measured_at, &self.local_date, &self.time_zone)
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(())
    }
}

async fn add_weight(
    state: Owner,
    Json(weight): Json<NewWeight>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    weight.validate()?;
    let id = state
        .db(move |conn, user_id| {
            tracker_db::weigh_ins::add(
                conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: user_id,
                    measured_at: &weight.measured_at,
                    local_date: &weight.local_date,
                    time_zone: &weight.time_zone,
                    kg: weight.kg,
                },
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

async fn list_weights(
    state: Owner,
) -> Result<Json<Vec<tracker_db::weigh_ins::WeighIn>>, StatusCode> {
    let weights = state
        .db(move |conn, user_id| tracker_db::weigh_ins::list(conn, user_id))
        .await?;
    Ok(Json(weights))
}

async fn update_weight(
    state: Owner,
    Path(id): Path<String>,
    Json(weight): Json<NewWeight>,
) -> Result<StatusCode, StatusCode> {
    weight.validate()?;
    no_content_or_not_found(
        state
            .db(move |conn, user_id| {
                tracker_db::weigh_ins::update(
                    conn,
                    &id,
                    &tracker_db::weigh_ins::NewWeighIn {
                        user_id: user_id,
                        measured_at: &weight.measured_at,
                        local_date: &weight.local_date,
                        time_zone: &weight.time_zone,
                        kg: weight.kg,
                    },
                )
            })
            .await?,
    )
}

async fn delete_weight(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| tracker_db::weigh_ins::delete(conn, user_id, &id))
            .await?,
    )
}

#[derive(Serialize)]
struct DailyTotal {
    key: String,
    amount: f64,
}

#[derive(Serialize)]
struct DailySummary {
    entry_count: u32,
    logged: bool,
    incomplete: bool,
    nutrients: Vec<DailyTotal>,
}

async fn day_summary(
    state: Owner,
    Path(date): Path<String>,
) -> Result<Json<DailySummary>, StatusCode> {
    let summary = state
        .db(move |conn, user_id| tracker_db::summary::for_day(conn, user_id, &date))
        .await?;
    Ok(Json(DailySummary {
        entry_count: summary.entry_count,
        logged: summary.logged,
        incomplete: summary.incomplete,
        nutrients: summary
            .nutrients
            .into_iter()
            .map(|(key, amount)| DailyTotal { key, amount })
            .collect(),
    }))
}

#[derive(Serialize)]
struct TodaySummary {
    date: String,
    diary: DailySummary,
    target: Option<TargetPayload>,
    trend_kg: Option<f64>,
}

/// The phone supplies its local date; the server never guesses its zone.
async fn today_summary(
    state: Owner,
    Query(params): Query<DiaryParams>,
) -> Result<Json<TodaySummary>, StatusCode> {
    let day =
        NaiveDate::parse_from_str(&params.date, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    let today = reporting_today(params.today)?;
    let (summary, target, weights, inferred_trend) = state
        .db(move |conn, user_id| {
            Ok((
                tracker_db::summary::for_day_at(conn, user_id, &params.date, &today)?,
                target_for_day_at(conn, user_id, day, &today)?,
                tracker_db::weigh_ins::list(conn, user_id)?,
                expenditure_history_at(conn, user_id, day, &today)?
                    .last()
                    .and_then(|p| p.trend_kg),
            ))
        })
        .await?;
    let measurements: Vec<_> = weights
        .into_iter()
        .filter_map(|weight| {
            let measured = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d").ok()?;
            (measured <= day).then_some(tracker_core::trend::WeighIn {
                day: measured.num_days_from_ce(),
                kg: weight.kg,
            })
        })
        .collect();
    let trend_kg = inferred_trend.or_else(|| {
        tracker_core::trend::causal_trend_weights(&measurements, 0.1)
            .and_then(|points| points.last().map(|p| p.kg))
    });
    Ok(Json(TodaySummary {
        date: day.to_string(),
        diary: DailySummary {
            entry_count: summary.entry_count,
            logged: summary.logged,
            incomplete: summary.incomplete,
            nutrients: summary
                .nutrients
                .into_iter()
                .map(|(key, amount)| DailyTotal { key, amount })
                .collect(),
        },
        target,
        trend_kg,
    }))
}

#[derive(Deserialize)]
struct Completeness {
    complete: bool,
}

async fn clear_day(state: Owner, Path(date): Path<String>) -> Result<StatusCode, StatusCode> {
    NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    state
        .db(move |conn, user_id| tracker_db::summary::clear_override(conn, user_id, &date))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mark_day(
    state: Owner,
    Path(date): Path<String>,
    Json(body): Json<Completeness>,
) -> Result<StatusCode, StatusCode> {
    NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    state
        .db(move |conn, user_id| {
            tracker_db::summary::set_complete(conn, user_id, &date, body.complete)
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Clone)]
struct TrendPoint {
    date: String,
    kg: f64,
}

#[derive(Serialize, Clone)]
struct ExpenditurePoint {
    date: String,
    kcal: Option<f64>,
    lower80: Option<f64>,
    upper80: Option<f64>,
    lower50: Option<f64>,
    upper50: Option<f64>,
    trend_kg: Option<f64>,
    updated: bool,
    intake_kcal: Option<f64>,
    reference_kcal: Option<f64>,
}

fn bad_estimate() -> tracker_db::rusqlite::Error {
    tracker_db::rusqlite::Error::InvalidParameterName("expenditure inputs".into())
}

fn formula_prior_for(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
) -> tracker_db::rusqlite::Result<tracker_core::expenditure::Prior> {
    let profile = tracker_db::profile::get(conn, user_id)?.ok_or_else(bad_estimate)?;
    let birth =
        NaiveDate::parse_from_str(&profile.birth_date, "%Y-%m-%d").map_err(|_| bad_estimate())?;
    let age = day
        .years_since(birth)
        .filter(|a| *a > 0)
        .ok_or_else(bad_estimate)?;
    let weight = tracker_db::weigh_ins::list(conn, user_id)?
        .into_iter()
        .rev()
        .find(|w| w.local_date.as_str() <= day.to_string().as_str())
        .ok_or_else(bad_estimate)?;
    let sex = match profile.formula_sex.as_str() {
        "male" => tracker_core::expenditure::FormulaSex::Male,
        "female" => tracker_core::expenditure::FormulaSex::Female,
        _ => return Err(bad_estimate()),
    };
    let mean = tracker_core::expenditure::formula_estimate(
        weight.kg,
        profile.height_cm,
        f64::from(age),
        sex,
        profile.activity_factor,
    )
    .ok_or_else(bad_estimate)?;
    tracker_core::expenditure::formula_prior(mean).ok_or_else(bad_estimate)
}

fn program_prior(
    conn: &Connection,
    user_id: &str,
    goal: &tracker_db::goals::Goal,
    end: NaiveDate,
) -> tracker_db::rusqlite::Result<tracker_core::expenditure::Prior> {
    match (goal.prior_mean, goal.prior_sd) {
        (Some(mean), Some(sd)) => {
            tracker_core::expenditure::Prior::new(mean, sd).ok_or_else(bad_estimate)
        }
        // Pre-migration goals were not seeded: keep their historical
        // behavior, but never use a MacroFactor expenditure as a prior.
        _ => formula_prior_for(conn, user_id, end),
    }
}

fn expenditure_history(
    conn: &Connection,
    user_id: &str,
    end: NaiveDate,
) -> tracker_db::rusqlite::Result<Vec<ExpenditurePoint>> {
    expenditure_history_at(conn, user_id, end, &utc_today().to_string())
}

fn expenditure_history_at(
    conn: &Connection,
    user_id: &str,
    end: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<Vec<ExpenditurePoint>> {
    use std::collections::BTreeMap;
    let reference: BTreeMap<_, _> =
        tracker_db::reference_expenditure::through(conn, user_id, &end.to_string())?
            .into_iter()
            .collect();
    let programs = tracker_db::programs::timeline(conn, user_id, &end.to_string())?;
    let weights = tracker_db::weigh_ins::list(conn, user_id)?;
    let mut measured = BTreeMap::<i32, (f64, usize)>::new();
    for weight in weights {
        if let Ok(day) = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d") {
            if day <= end {
                let entry = measured.entry(day.num_days_from_ce()).or_insert((0.0, 0));
                entry.0 += weight.kg;
                entry.1 += 1;
            }
        }
    }
    let start = programs
        .first()
        .and_then(|p| NaiveDate::parse_from_str(&p.started_on, "%Y-%m-%d").ok());
    let first = measured
        .keys()
        .next()
        .copied()
        .into_iter()
        .chain(start.map(|d| d.num_days_from_ce()))
        .min();
    let mut days = Vec::new();
    if let Some(first) = first {
        for number in first..=end.num_days_from_ce() {
            let day = NaiveDate::from_num_days_from_ce_opt(number).ok_or_else(bad_estimate)?;
            if Some(day) < start {
                continue;
            }
            let summary = tracker_db::summary::for_day_at(conn, user_id, &day.to_string(), today)?;
            let intake = if !summary.logged {
                None
            } else {
                summary
                    .nutrients
                    .iter()
                    .find(|(key, _)| key == "energy")
                    .map(|(_, amount)| *amount)
            };
            days.push(tracker_core::expenditure::Day {
                day: number,
                weight_kg: measured
                    .get(&number)
                    .map(|(sum, count)| sum / *count as f64),
                intake_kcal: intake,
            });
        }
    }
    let mut estimates = BTreeMap::new();
    for program in &programs {
        let from = NaiveDate::parse_from_str(&program.started_on, "%Y-%m-%d")
            .map_err(|_| bad_estimate())?
            .num_days_from_ce();
        let through = program
            .ended_on
            .as_deref()
            .map(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d"))
            .transpose()
            .map_err(|_| bad_estimate())?
            .unwrap_or(end)
            .min(end)
            .num_days_from_ce();
        let segment: Vec<_> = days
            .iter()
            .copied()
            .filter(|day| day.day >= from && day.day <= through)
            .skip_while(|day| measured.range(..=day.day).next_back().is_none())
            .collect();
        let Some(first) = segment.first() else {
            continue;
        };
        let initial_kg = measured
            .range(..=first.day)
            .next_back()
            .map(|(_, (sum, count))| sum / *count as f64);
        let seed_date = NaiveDate::from_num_days_from_ce_opt(first.day).ok_or_else(bad_estimate)?;
        let prior = if let Some(goal) = &program.goal {
            // Freeze legacy formula priors too, so later program/profile edits
            // cannot change the starting distribution of an earlier interval.
            let prior = program_prior(conn, user_id, goal, seed_date).ok();
            if let Some(prior) = prior {
                conn.execute(
                    "UPDATE goals SET prior_mean=?1,prior_sd=?2 WHERE id=?3 AND prior_mean IS NULL",
                    tracker_db::rusqlite::params![prior.mean, prior.sd, goal.id],
                )?;
            }
            prior
        } else {
            match tracker_db::programs::default_prior(conn, user_id)? {
                Some(prior) => Some(prior),
                None => {
                    let prior = formula_prior_for(conn, user_id, seed_date).ok();
                    if let Some(prior) = prior {
                        tracker_db::programs::freeze_default_prior(conn, user_id, prior)?;
                    }
                    prior
                }
            }
        };
        if let Some(points) = prior.and_then(|prior| {
            initial_kg.and_then(|kg| tracker_core::expenditure::infer(&segment, prior, kg))
        }) {
            estimates.extend(
                segment
                    .iter()
                    .zip(points)
                    .map(|(day, point)| (day.day, point)),
            );
        }
    }
    let mut output = BTreeMap::new();
    for day in &days {
        let date = NaiveDate::from_num_days_from_ce_opt(day.day)
            .expect("valid day")
            .to_string();
        let estimate = estimates.get(&day.day);
        output.insert(
            date.clone(),
            ExpenditurePoint {
                date: date.clone(),
                kcal: estimate.map(|p| p.mean),
                lower80: estimate.map(|p| p.lower80),
                upper80: estimate.map(|p| p.upper80),
                lower50: estimate.map(|p| p.lower50),
                upper50: estimate.map(|p| p.upper50),
                trend_kg: estimate.map(|p| p.tissue_kg),
                updated: estimate.is_some_and(|p| p.updated),
                intake_kcal: day.intake_kcal,
                reference_kcal: reference.get(&date).copied(),
            },
        );
    }
    for (date, kcal) in reference {
        output.entry(date.clone()).or_insert(ExpenditurePoint {
            date,
            kcal: None,
            lower80: None,
            upper80: None,
            lower50: None,
            upper50: None,
            trend_kg: None,
            updated: false,
            intake_kcal: None,
            reference_kcal: Some(kcal),
        });
    }
    Ok(output.into_values().collect())
}

async fn expenditure_series(
    state: Owner,
    Query(params): Query<DiaryParams>,
) -> Result<Json<Vec<ExpenditurePoint>>, StatusCode> {
    let day =
        NaiveDate::parse_from_str(&params.date, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    let today = reporting_today(params.today)?;
    Ok(Json(
        state
            .db(move |conn, user_id| expenditure_history_at(conn, user_id, day, &today))
            .await?,
    ))
}

#[derive(Deserialize)]
struct OptionalDate {
    date: Option<String>,
}

async fn weight_trend(
    state: Owner,
    Query(params): Query<OptionalDate>,
) -> Result<Json<Vec<TrendPoint>>, StatusCode> {
    let end = params
        .date
        .as_deref()
        .map(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d"))
        .transpose()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let (weights, model) = state
        .db(move |conn, user_id| {
            let weights = tracker_db::weigh_ins::list(conn, user_id)?;
            let end = end.or_else(|| {
                weights
                    .last()
                    .and_then(|w| NaiveDate::parse_from_str(&w.local_date, "%Y-%m-%d").ok())
            });
            let model = end
                .map(|day| expenditure_history(conn, user_id, day))
                .transpose()?;
            Ok((weights, model.unwrap_or_default()))
        })
        .await?;
    let measurements: Vec<_> = weights
        .into_iter()
        .map(|weight| {
            let day = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d")
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                .num_days_from_ce();
            Ok(tracker_core::trend::WeighIn { day, kg: weight.kg })
        })
        .collect::<Result<_, StatusCode>>()?;
    let trend = tracker_core::trend::causal_trend_weights(&measurements, 0.1)
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut points: std::collections::BTreeMap<String, f64> = trend
        .into_iter()
        .map(|point| {
            let date = NaiveDate::from_num_days_from_ce_opt(point.day)
                .expect("valid day")
                .to_string();
            (date, point.kg)
        })
        .collect();
    for point in model {
        if let Some(kg) = point.trend_kg {
            points.insert(point.date, kg);
        }
    }
    Ok(Json(
        points
            .into_iter()
            .map(|(date, kg)| TrendPoint { date, kg })
            .collect(),
    ))
}

async fn get_profile(state: Owner) -> Result<Json<tracker_db::profile::Profile>, StatusCode> {
    let profile = state
        .db(move |conn, user_id| tracker_db::profile::get(conn, user_id))
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(profile))
}

async fn put_profile(
    state: Owner,
    Json(profile): Json<tracker_db::profile::Profile>,
) -> Result<StatusCode, StatusCode> {
    if NaiveDate::parse_from_str(&profile.birth_date, "%Y-%m-%d").is_err() {
        return Err(StatusCode::BAD_REQUEST);
    }
    state
        .db(move |conn, user_id| tracker_db::profile::save(conn, user_id, &profile))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct NewGoal {
    rate_kg_week: Option<f64>,
    rate_percent_week: Option<f64>,
    protein_g_kg: f64,
    fat_g_kg: f64,
    started_on: String,
    prior_mean: f64,
    prior_sd: f64,
    target_weight_kg: Option<f64>,
}

#[derive(Serialize)]
struct GoalPayload {
    id: String,
    rate_kg_week: Option<f64>,
    rate_percent_week: Option<f64>,
    protein_g_kg: f64,
    fat_g_kg: f64,
    started_on: Option<String>,
    prior_mean: Option<f64>,
    prior_sd: Option<f64>,
    target_weight_kg: Option<f64>,
}

async fn get_goal(state: Owner) -> Result<Json<GoalPayload>, StatusCode> {
    let goal = state
        .db(move |conn, user_id| tracker_db::goals::current(conn, user_id))
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(GoalPayload {
        id: goal.id,
        rate_kg_week: goal
            .rate_percent_week
            .is_none()
            .then_some(goal.rate_kg_week),
        rate_percent_week: goal.rate_percent_week,
        protein_g_kg: goal.protein_g_kg,
        fat_g_kg: goal.fat_g_kg,
        started_on: goal.started_on,
        prior_mean: goal.prior_mean,
        prior_sd: goal.prior_sd,
        target_weight_kg: goal.target_weight_kg,
    }))
}

async fn set_goal(
    state: Owner,
    Json(goal): Json<NewGoal>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    let prior = tracker_core::expenditure::Prior::new(goal.prior_mean, goal.prior_sd)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let start = NaiveDate::parse_from_str(&goal.started_on, "%Y-%m-%d")
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if goal
        .target_weight_kg
        .is_some_and(|kg| !kg.is_finite() || kg <= 0.0)
        || start > utc_today()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = state
        .db(move |conn, user_id| {
            tracker_db::goals::start_program_with_target(
                conn,
                user_id,
                goal.rate_kg_week,
                goal.rate_percent_week,
                goal.protein_g_kg,
                goal.fat_g_kg,
                &goal.started_on,
                prior,
                goal.target_weight_kg,
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

#[derive(Serialize)]
struct PriorPayload {
    mean: f64,
    sd: f64,
    lower80: f64,
    upper80: f64,
}

async fn preview_prior(
    state: Owner,
    Query(params): Query<DiaryParams>,
) -> Result<Json<PriorPayload>, StatusCode> {
    let date =
        NaiveDate::parse_from_str(&params.date, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    let prior = state
        .db(move |conn, user_id| formula_prior_for(conn, user_id, date))
        .await?;
    let (lower80, upper80) = prior.interval80();
    Ok(Json(PriorPayload {
        mean: prior.mean,
        sd: prior.sd,
        lower80,
        upper80,
    }))
}

#[derive(Serialize)]
struct TargetPayload {
    week_start: String,
    calories: f64,
    protein_g: f64,
    fat_g: f64,
    carbohydrate_g: f64,
    fibre_g: Option<f64>,
    expenditure_kcal: Option<f64>,
    source: &'static str,
}

impl From<tracker_db::goals::WeeklyTarget> for TargetPayload {
    fn from(target: tracker_db::goals::WeeklyTarget) -> Self {
        Self {
            week_start: target.week_start,
            calories: target.calories,
            protein_g: target.protein_g,
            fat_g: target.fat_g,
            carbohydrate_g: target.carbohydrate_g,
            fibre_g: Some(target.fibre_g),
            expenditure_kcal: None,
            source: "weekly",
        }
    }
}

fn target_for_day(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
    target_for_day_at(conn, user_id, day, &utc_today().to_string())
}

fn target_for_day_at(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
    today: &str,
) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
    target_for_day_with_history(conn, user_id, day, today, None)
}

/// Reports reuse one inferred history rather than recalculating it for each day.
fn target_for_day_with_history(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
    today: &str,
    history: Option<&[ExpenditurePoint]>,
) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
    let monday = program_week_start(conn, user_id, day)?;
    let program = tracker_db::programs::for_date(conn, user_id, &day.to_string())?;
    if let Some(goal) = program.as_ref().and_then(|program| program.goal.as_ref()) {
        if let Some(target) =
            tracker_db::goals::for_program_week(conn, user_id, &goal.id, &monday.to_string())?
        {
            return Ok(Some(target.into()));
        }
    }
    if let Some(program) = &program {
        let computed;
        let history = match history {
            Some(history) => history,
            None => {
                computed = expenditure_history_at(conn, user_id, day, today)?;
                &computed
            }
        };
        let date = day.to_string();
        if let Some(point) = history.iter().rev().find(|point| point.date <= date) {
            if let (Some(expenditure), Some(kg)) = (point.kcal, point.trend_kg) {
                let goal = program.goal.as_ref();
                let rate = goal.map_or(0.0, |g| {
                    g.rate_percent_week
                        .map_or(g.rate_kg_week, |percent| kg * percent / 100.0)
                });
                if let Some(target) = tracker_core::targets::weekly_targets(
                    expenditure,
                    rate,
                    kg,
                    tracker_core::targets::MacroStrategy {
                        protein_g_per_kg: goal.map_or(1.5, |g| g.protein_g_kg),
                        fat_g_per_kg: goal.map_or(0.8, |g| g.fat_g_kg),
                        ..Default::default()
                    },
                ) {
                    return Ok(Some(TargetPayload {
                        week_start: monday.to_string(),
                        calories: target.calories,
                        protein_g: target.protein_g,
                        fat_g: target.fat_g,
                        carbohydrate_g: target.carbohydrate_g,
                        fibre_g: Some(target.fibre_g),
                        expenditure_kcal: Some(expenditure),
                        source: "inferred",
                    }));
                }
            }
        }
    }
    Ok(tracker_db::historical_targets::for_date(
        conn,
        user_id,
        &day.to_string(),
        day.weekday().num_days_from_monday() as i32,
    )?
    .map(|target| TargetPayload {
        week_start: monday.to_string(),
        calories: target.calories,
        protein_g: target.protein_g,
        fat_g: target.fat_g,
        carbohydrate_g: target.carbohydrate_g,
        fibre_g: None,
        expenditure_kcal: target.expenditure_kcal,
        source: "import",
    }))
}

#[cfg(test)]
#[test]
fn preferred_program_week_boundary() {
    let conn = tracker_db::open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('week-user')", [])
        .unwrap();
    let day = NaiveDate::from_ymd_opt(2026, 1, 4).unwrap();
    assert_eq!(
        program_week_start(&conn, "week-user", day)
            .unwrap()
            .to_string(),
        "2025-12-29"
    );
    tracker_db::preferences::set_week_start(&conn, "week-user", "sunday").unwrap();
    assert_eq!(program_week_start(&conn, "week-user", day).unwrap(), day);
}

fn program_week_start(
    conn: &Connection,
    user_id: &str,
    day: NaiveDate,
) -> tracker_db::rusqlite::Result<NaiveDate> {
    let offset = if tracker_db::preferences::week_start(conn, user_id)? == "sunday" {
        day.weekday().num_days_from_sunday()
    } else {
        day.weekday().num_days_from_monday()
    };
    Ok(day - Duration::days(i64::from(offset)))
}

async fn week_target(
    state: Owner,
    Path(date): Path<String>,
) -> Result<Json<TargetPayload>, StatusCode> {
    let day = NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    let target = state
        .db(move |conn, user_id| target_for_day(conn, user_id, day))
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(target))
}

#[derive(Serialize, Deserialize)]
struct PreferencesPayload {
    weight_unit: String,
    #[serde(default)]
    week_start: Option<String>,
    #[serde(default)]
    diary_show_all_hours: Option<bool>,
    #[serde(default)]
    diary_start_hour: Option<u8>,
    #[serde(default)]
    diary_end_hour: Option<u8>,
}

async fn get_preferences(state: Owner) -> Result<Json<PreferencesPayload>, StatusCode> {
    let (unit, week_start, diary_show_all_hours, (start_hour, end_hour)) = state
        .db(move |conn, user_id| {
            Ok((
                tracker_db::preferences::weight_unit(conn, user_id)?,
                tracker_db::preferences::week_start(conn, user_id)?,
                tracker_db::preferences::diary_show_all_hours(conn, user_id)?,
                tracker_db::preferences::diary_hour_range(conn, user_id)?,
            ))
        })
        .await?;
    Ok(Json(PreferencesPayload {
        weight_unit: match unit {
            tracker_core::units::WeightUnit::Kilogram => "kg",
            tracker_core::units::WeightUnit::Pound => "lb",
        }
        .into(),
        week_start: Some(week_start),
        diary_show_all_hours: Some(diary_show_all_hours),
        diary_start_hour: Some(start_hour),
        diary_end_hour: Some(end_hour),
    }))
}

async fn put_preferences(
    state: Owner,
    Json(payload): Json<PreferencesPayload>,
) -> Result<StatusCode, StatusCode> {
    let unit = match payload.weight_unit.as_str() {
        "kg" => tracker_core::units::WeightUnit::Kilogram,
        "lb" => tracker_core::units::WeightUnit::Pound,
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    if payload.diary_start_hour.is_some_and(|hour| hour > 23)
        || payload.diary_end_hour.is_some_and(|hour| hour > 23)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if payload
        .week_start
        .as_deref()
        .is_some_and(|start| !matches!(start, "monday" | "sunday"))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    state
        .db(move |conn, user_id| {
            let tx = conn.transaction()?;
            tracker_db::preferences::set_weight_unit(&tx, user_id, unit)?;
            if let Some(start) = payload.week_start {
                tracker_db::preferences::set_week_start(&tx, user_id, &start)?;
            }
            if let Some(show) = payload.diary_show_all_hours {
                tracker_db::preferences::set_diary_show_all_hours(&tx, user_id, show)?;
            }
            if payload.diary_start_hour.is_some() || payload.diary_end_hour.is_some() {
                let (start, end) = tracker_db::preferences::diary_hour_range(&tx, user_id)?;
                tracker_db::preferences::set_diary_hour_range(
                    &tx,
                    user_id,
                    payload.diary_start_hour.unwrap_or(start),
                    payload.diary_end_hour.unwrap_or(end),
                )?;
            }
            tx.commit()
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct RecipeItem {
    food_id: String,
    portion_id: String,
    quantity: f64,
    #[serde(default)]
    source: Option<tracker_db::recipes::IngredientSource>,
}

#[derive(Deserialize)]
struct NewRecipe {
    name: String,
    cooked_grams: f64,
    servings: f64,
    #[serde(default)]
    item_yield: Option<tracker_db::recipes::ItemYield>,
    #[serde(default)]
    import_source: Option<tracker_db::recipes::RecipeSource>,
    ingredients: Vec<RecipeItem>,
}

fn validate_recipe_url(url: &str) -> Result<(), StatusCode> {
    let parsed = reqwest::Url::parse(url).map_err(|_| StatusCode::BAD_REQUEST)?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || url.len() > 2048
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(())
}

fn validate_recipe_source(recipe: &NewRecipe) -> Result<(), StatusCode> {
    use tracker_db::recipes::RecipeSource;
    match &recipe.import_source {
        Some(RecipeSource::Url { url }) => {
            validate_recipe_url(url)?;
        }
        Some(RecipeSource::Photo { image }) => {
            ai::image_parts(image)?;
        }
        None => {}
    }
    if recipe.ingredients.iter().any(|item| {
        item.source.as_ref().is_some_and(|source| {
            source.text.len() > 2000
                || source
                    .grams
                    .is_some_and(|grams| !grams.is_finite() || grams < 0.0)
        })
    }) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(())
}

#[derive(Deserialize)]
struct RecipeReferenceUrl {
    url: String,
}

async fn set_recipe_reference_url(
    state: Owner,
    Path(id): Path<String>,
    Json(payload): Json<RecipeReferenceUrl>,
) -> Result<StatusCode, StatusCode> {
    let url = payload.url.trim().to_string();
    if !url.is_empty() {
        validate_recipe_url(&url)?;
    }
    let found = state
        .db(move |conn, user_id| {
            tracker_db::recipes::set_reference_url(
                conn,
                user_id,
                &id,
                if url.is_empty() { None } else { Some(&url) },
            )
        })
        .await?;
    no_content_or_not_found(found)
}

async fn get_recipe(
    state: Owner,
    Path(id): Path<String>,
) -> Result<Json<tracker_db::recipes::RecipeDetail>, StatusCode> {
    state
        .db(move |conn, user_id| tracker_db::recipes::get(conn, user_id, &id))
        .await?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Deserialize)]
struct EditRecipe {
    #[serde(flatten)]
    recipe: NewRecipe,
    revise_history: bool,
    #[serde(default)]
    use_ingredient_nutrition: bool,
}

async fn edit_recipe(
    state: Owner,
    Path(id): Path<String>,
    Json(payload): Json<EditRecipe>,
) -> Result<StatusCode, StatusCode> {
    validate_recipe_source(&payload.recipe)?;
    let found = state
        .db(move |conn, user_id| {
            let items: Vec<_> = payload
                .recipe
                .ingredients
                .iter()
                .map(|item| tracker_db::recipes::RecipeIngredient {
                    food_id: &item.food_id,
                    portion_id: &item.portion_id,
                    quantity: item.quantity,
                    source: item.source.as_ref(),
                })
                .collect();
            tracker_db::recipes::update_with_items(
                conn,
                user_id,
                &id,
                &payload.recipe.name,
                payload.recipe.cooked_grams,
                payload.recipe.servings,
                &items,
                payload.revise_history,
                payload.use_ingredient_nutrition,
                payload.recipe.item_yield.as_ref(),
                payload.recipe.import_source.as_ref(),
            )
        })
        .await?;
    no_content_or_not_found(found)
}

async fn list_recipes(state: Owner) -> Result<Json<Vec<Food>>, StatusCode> {
    let recipes = state
        .db(move |conn, user_id| tracker_db::recipes::list(conn, user_id))
        .await?;
    Ok(Json(recipes.into_iter().map(Food::from).collect()))
}

async fn create_recipe(
    state: Owner,
    Json(recipe): Json<NewRecipe>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    validate_recipe_source(&recipe)?;
    let food_id = state
        .db(move |conn, user_id| {
            let ingredients: Vec<_> = recipe
                .ingredients
                .iter()
                .map(|item| tracker_db::recipes::RecipeIngredient {
                    food_id: &item.food_id,
                    portion_id: &item.portion_id,
                    quantity: item.quantity,
                    source: item.source.as_ref(),
                })
                .collect();
            tracker_db::recipes::create_with_items(
                conn,
                user_id,
                &recipe.name,
                recipe.cooked_grams,
                recipe.servings,
                &ingredients,
                recipe.item_yield.as_ref(),
                recipe.import_source.as_ref(),
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id: food_id })))
}

#[derive(Deserialize)]
struct CustomPortion {
    name: String,
    grams: f64,
    is_label_serving: bool,
}

#[derive(Deserialize)]
struct CustomFoodPayload {
    name: String,
    brand: Option<String>,
    nutrients: std::collections::BTreeMap<String, f64>,
    portions: Vec<CustomPortion>,
    barcodes: Vec<String>,
    staging_id: Option<String>,
    portion_reference: Option<tracker_db::custom_foods::PortionReference>,
}

async fn list_custom_foods(state: Owner) -> Result<Json<Vec<Food>>, StatusCode> {
    let foods = state
        .db(move |conn, user_id| tracker_db::custom_foods::list(conn, user_id))
        .await?;
    Ok(Json(foods.into_iter().map(Food::from).collect()))
}

#[derive(Deserialize)]
struct EditCustomFood {
    #[serde(flatten)]
    food: CustomFoodPayload,
    revise_history: bool,
}

async fn edit_custom_food(
    state: Owner,
    Path(id): Path<String>,
    Json(payload): Json<EditCustomFood>,
) -> Result<StatusCode, StatusCode> {
    let found = state
        .db(move |conn, user_id| {
            let food = payload.food;
            let nutrients: Vec<_> = food
                .nutrients
                .iter()
                .map(|(k, v)| (k.as_str(), *v))
                .collect();
            let portions: Vec<_> = food
                .portions
                .iter()
                .map(|p| foods::NewPortion {
                    name: p.name.clone(),
                    grams: p.grams,
                    is_label_serving: p.is_label_serving,
                })
                .collect();
            let barcodes: Vec<_> = food.barcodes.iter().map(String::as_str).collect();
            tracker_db::custom_foods::update(
                conn,
                user_id,
                &id,
                &tracker_db::custom_foods::CustomFood {
                    name: &food.name,
                    brand: food.brand.as_deref(),
                    nutrients: &nutrients,
                    portions: &portions,
                    barcodes: &barcodes,
                },
                payload.revise_history,
            )
        })
        .await?;
    no_content_or_not_found(found)
}

async fn create_custom_food(
    state: Owner,
    Json(food): Json<CustomFoodPayload>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    let id = state
        .db(move |conn, user_id| {
            let nutrients: Vec<_> = food
                .nutrients
                .iter()
                .map(|(key, value)| (key.as_str(), *value))
                .collect();
            let portions: Vec<_> = food
                .portions
                .iter()
                .map(|p| foods::NewPortion {
                    name: p.name.clone(),
                    grams: p.grams,
                    is_label_serving: p.is_label_serving,
                })
                .collect();
            let barcodes: Vec<_> = food.barcodes.iter().map(String::as_str).collect();
            tracker_db::custom_foods::create_with_reference(
                conn,
                user_id,
                &tracker_db::custom_foods::CustomFood {
                    name: &food.name,
                    brand: food.brand.as_deref(),
                    nutrients: &nutrients,
                    portions: &portions,
                    barcodes: &barcodes,
                },
                food.staging_id.as_deref(),
                food.portion_reference.as_ref(),
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

#[cfg(feature = "web")]
#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/build/"]
struct WebAssets;

#[cfg(feature = "web")]
async fn frontend(uri: axum::http::Uri) -> axum::response::Response {
    use axum::{http::header, response::IntoResponse};
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let asset = if path.is_empty() { "index.html" } else { path };
    let found = WebAssets::get(asset);
    // The static adapter generates one HTML entry point; client-side
    // navigation owns paths without an extension, not missing assets.
    let (name, file) = match found {
        Some(file) => (asset, file),
        None if !asset.contains('.') => match WebAssets::get("index.html") {
            Some(file) => ("index.html", file),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
        None => return StatusCode::NOT_FOUND.into_response(),
    };
    let mime = if name.ends_with(".js") {
        "text/javascript"
    } else if name.ends_with(".css") {
        "text/css"
    } else if name.ends_with(".json") {
        "application/json"
    } else if name.ends_with(".svg") {
        "image/svg+xml"
    } else if name.ends_with(".png") {
        "image/png"
    } else if name.ends_with(".ico") {
        "image/x-icon"
    } else if name.ends_with(".wasm") {
        "application/wasm"
    } else if name.ends_with(".woff2") {
        "font/woff2"
    } else {
        "text/html; charset=utf-8"
    };
    let cache = if name.starts_with("_app/immutable/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
        file.data.into_owned(),
    )
        .into_response()
}

fn app(state: AppState) -> Router {
    let router = Router::new()
        .merge(import::route())
        .merge(programs::route())
        .merge(label_scan::route())
        .merge(ai_debug::route())
        .merge(recipe_import::url_route())
        .merge(recipe_import::photo_route())
        .merge(restore::route())
        .merge(library::route())
        .merge(sharing::route())
        .route("/api/v1/nutrients", get(nutrient_definitions))
        .route("/api/v1/describe", axum::routing::post(describe::describe))
        .route("/api/v1/ai/keys", get(ai_key::status).post(ai_key::add))
        .route(
            "/api/v1/ai/keys/{id}",
            axum::routing::delete(ai_key::remove),
        )
        .route("/api/v1/ai/selection", axum::routing::put(ai_key::select))
        .route(
            "/api/v1/ai/routing",
            axum::routing::put(ai_key::set_routing),
        )
        .route(
            "/api/v1/foods/classify",
            axum::routing::post(food_classifier::classify),
        )
        .route(
            "/api/v1/foods/serving-lookup",
            axum::routing::post(serving_lookup::lookup),
        )
        .route("/api/v1/foods/search", get(search))
        .route("/api/v1/favorites", get(list_favorites))
        .route(
            "/api/v1/favorites/{id}",
            axum::routing::put(add_favorite).delete(remove_favorite),
        )
        .route("/api/v1/foods/barcode/{code}", get(barcode))
        .route("/api/v1/foods/{id}", get(food_detail))
        .route("/api/v1/diary", get(diary_for_day).post(add_diary_entry))
        .route(
            "/api/v1/diary/transfer",
            axum::routing::post(transfer_diary_entries),
        )
        .route(
            "/api/v1/diary/{id}/recipe",
            get(diary_recipes::get).put(diary_recipes::save),
        )
        .route(
            "/api/v1/diary/{id}",
            axum::routing::delete(delete_diary_entry).patch(update_diary_amount),
        )
        .route("/api/v1/weigh-ins", get(list_weights).post(add_weight))
        .route(
            "/api/v1/weigh-ins/{id}",
            axum::routing::delete(delete_weight).put(update_weight),
        )
        .route("/api/v1/weight-trend", get(weight_trend))
        .route("/api/v1/expenditure", get(expenditure_series))
        .route("/api/v1/summary/{date}", get(day_summary))
        .route("/api/v1/summary/today", get(today_summary))
        .route(
            "/api/v1/logged-days/{date}",
            axum::routing::put(mark_day).delete(clear_day),
        )
        .route("/api/v1/profile", get(get_profile).put(put_profile))
        .route(
            "/api/v1/preferences",
            get(get_preferences).put(put_preferences),
        )
        .route("/api/v1/goal", get(get_goal).post(set_goal))
        .route("/api/v1/goal-prior", get(preview_prior))
        .route(
            "/api/v1/recipes",
            get(list_recipes)
                .post(create_recipe)
                .layer(axum::extract::DefaultBodyLimit::max(8_200_000)),
        )
        .route(
            "/api/v1/recipes/{id}",
            get(get_recipe)
                .put(edit_recipe)
                .layer(axum::extract::DefaultBodyLimit::max(8_200_000)),
        )
        .route(
            "/api/v1/recipes/{id}/reference-url",
            axum::routing::put(set_recipe_reference_url),
        )
        .route(
            "/api/v1/custom-foods",
            get(list_custom_foods).post(create_custom_food),
        )
        .route(
            "/api/v1/custom-foods/{id}",
            axum::routing::put(edit_custom_food),
        )
        .route("/api/v1/targets/{date}", get(week_target))
        .route("/api/v1/foods/usage", get(food_usage))
        .route("/api/v1/diary/dates", get(diary_dates))
        .route("/api/v1/diary/balance", get(diary_balance))
        .route("/api/v1/diary/macros", get(macro_reports::series))
        .route(
            "/api/v1/check-ins/{date}",
            axum::routing::post(check_ins::check_in),
        );
    let router = router.with_state(state);
    #[cfg(feature = "web")]
    {
        router.fallback(frontend)
    }
    #[cfg(not(feature = "web"))]
    {
        router
    }
}

// Cargo aliases cannot wrap external commands. The run-web alias builds
// the binary normally, then this launcher re-executes it via Proton Pass CLI.
// No secret is injected into Cargo or its build scripts.
fn pass_cli_command(executable: &FilePath) -> Command {
    let mut command = Command::new("pass-cli");
    command
        .args(["run", "--env-file", ".env/server.env", "--"])
        .arg(executable);
    command
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if maintenance::run(std::env::args().skip(1).collect())? {
        return Ok(());
    }
    if std::env::args_os()
        .skip(1)
        .any(|arg| arg == std::ffi::OsStr::new("--with-pass-cli"))
    {
        let status = pass_cli_command(&std::env::current_exe()?).status()?;
        if !status.success() {
            std::process::exit(status.code().unwrap_or(1));
        }
        return Ok(());
    }
    let database = std::env::var_os("TRACKER_DATABASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/tracker.sqlite"));
    let address: SocketAddr = std::env::var("TRACKER_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:3000".into())
        .parse()?;
    let user_id = std::env::var("TRACKER_USER_ID").unwrap_or_else(|_| "single-user".into());
    drop(tracker_db::open(&database)?);
    let state = AppState {
        database: Arc::new(database),
    };
    let auth = auth::initialize(state.clone(), &user_id)?;
    ai_key::initialize()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    library::start(state.clone())
        .await
        .map_err(|code| format!("Could not resume library imports: {code}"))?;
    axum::serve(listener, auth::protect(app(state), auth)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    use tracker_core::food::FoodSource;

    #[tokio::test]
    async fn legacy_read_date_lookups_accept_unknown_date_strings_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: database.into(),
            user_id: "test-user".into(),
        });
        for uri in [
            "/api/v1/diary?date=invalid&today=invalid",
            "/api/v1/summary/invalid",
        ] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
        let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM log_entries", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn weight_validation_requires_positive_mass_and_consistent_recorded_day() {
        let mut weight = NewWeight {
            measured_at: "2026-01-01T04:30:00Z".into(),
            local_date: "2025-12-31".into(),
            time_zone: "America/Toronto".into(),
            kg: 80.0,
        };
        assert!(weight.validate().is_ok());
        for kg in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            weight.kg = kg;
            assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
        }
        weight.kg = 80.0;
        weight.local_date = "2026-01-01".into();
        assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
        weight.time_zone = "UTC".into();
        assert!(weight.validate().is_ok());
        weight.time_zone = "invalid".into();
        assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
        weight.time_zone = "UTC".into();
        weight.measured_at = "invalid".into();
        assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
    }

    #[tokio::test]
    async fn personal_read_responses_keep_exact_json_shapes() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('test');
             INSERT INTO profiles(user_id,formula_sex,birth_date,height_cm,activity_factor)
             VALUES ('test','female','1990-01-01',165,1.3);
             INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
             VALUES ('weight','test','2026-01-01T12:00:00Z','2026-01-01','UTC',80.2);
             INSERT INTO foods(id,source,name) VALUES ('food','cnf','Food');
             INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
             VALUES ('entry','test','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
             INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',100);",
        ).unwrap();
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test".into(),
        });
        for (path, expected) in [
            (
                "/api/v1/profile",
                r#"{"formula_sex":"female","birth_date":"1990-01-01","height_cm":165.0,"activity_factor":1.3}"#,
            ),
            (
                "/api/v1/weigh-ins",
                r#"[{"id":"weight","measured_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","kg":80.2}]"#,
            ),
            (
                "/api/v1/diary?date=2026-01-01",
                r#"[{"id":"entry","food_id":"food","food_name":"Food","is_recipe":false,"recipe_modified":false,"can_share":false,"brand":null,"portion_id":"100g","portion_name":"100 g","quantity":1.0,"grams":100.0,"eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC","nutrients":[{"key":"energy","amount":100.0}]}]"#,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert_eq!(body.as_ref(), expected.as_bytes(), "{path}");
        }
    }

    #[tokio::test]
    async fn researched_copy_preserves_nutrition_evidence_and_later_edits() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database.clone()),
            user_id: "test".into(),
        });
        let reference = serde_json::json!({"quantity":2.0,"label":"tsp","grams":5.6,
            "url":"https://example.com/source","quote":"1 tsp weighs 2.8 g","note":"Metric level teaspoon estimate."});
        let mut payload = serde_json::json!({"name":"Garlic powder copy","brand":null,"barcodes":[],
            "nutrients":{"energy":331,"protein":16.6},"portions":[{"name":"2 tsp","grams":5.6,"is_label_serving":true}],
            "portion_reference":reference});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/custom-foods")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let id = created["id"].as_str().unwrap();
        payload.as_object_mut().unwrap().remove("portion_reference");
        payload["revise_history"] = serde_json::json!(false);
        payload["portions"][0]["grams"] = serde_json::json!(6.0);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/v1/custom-foods/{id}"))
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let food: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(food["portion_reference"], reference);
        assert_eq!(food["portions"][0]["grams"], 6.0);
        assert!(
            food["nutrients"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["key"] == "energy" && n["amount_per_100g"] == 331.0)
        );
        let conn = tracker_db::open(&database).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM foods", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn run_web_launches_pass_cli_without_passing_a_secret_on_command_line() {
        let command = pass_cli_command(FilePath::new("/tmp/tracker-server"));
        assert_eq!(command.get_program(), "pass-cli");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(
            args,
            [
                "run",
                "--env-file",
                ".env/server.env",
                "--",
                "/tmp/tracker-server"
            ]
        );
    }

    #[cfg(feature = "web")]
    #[tokio::test]
    async fn serves_embedded_web_and_rejects_unknown_api_paths() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        tracker_db::open(&database).unwrap();
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for path in ["/", "/foods", "/settings", "/settings/accounts"] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert!(
                response.headers()["content-type"]
                    .to_str()
                    .unwrap()
                    .starts_with("text/html")
            );
        }
        let wasm = <WebAssets as rust_embed::RustEmbed>::iter()
            .find(|name| name.ends_with(".wasm"))
            .expect("scanner WASM in web build");
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/{wasm}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "application/wasm");
        assert!(
            response.headers()["cache-control"]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/missing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn expenditure_requires_ten_paired_days_and_keeps_reference_separate() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test')", [])
            .unwrap();
        tracker_db::goals::start_program(
            &mut conn,
            "test",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2000.0, 400.0).unwrap(),
        )
        .unwrap();
        tracker_db::reference_expenditure::save(&conn, "test", "2026-01-15", 9999.0).unwrap();
        let food_id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Meal".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 2400.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        for offset in 0..15 {
            let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + Duration::days(offset);
            let text = day.to_string();
            let instant = format!("{text}T12:00:00Z");
            tracker_db::weigh_ins::add(
                &conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: "test",
                    measured_at: &instant,
                    local_date: &text,
                    time_zone: "UTC",
                    kg: 80.0,
                },
            )
            .unwrap();
            if offset < 14 {
                tracker_db::diary::add_entry(
                    &mut conn,
                    &tracker_db::diary::NewEntry {
                        user_id: "test",
                        food_id: &food_id,
                        portion_id: foods::GRAMS_100_ID,
                        quantity: 1.0,
                        eaten_at: &instant,
                        local_date: &text,
                        time_zone: "UTC",
                    },
                )
                .unwrap();
            }
        }
        let end = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let points = expenditure_history(&conn, "test", end).unwrap();
        assert!(
            points[..9]
                .iter()
                .all(|point| point.kcal == Some(2000.0) && !point.updated)
        );
        assert!(points[9].updated);
        assert!(points[13].kcal.unwrap() > 2000.0 && points[13].kcal.unwrap() < 2400.0);
        assert_eq!(points[14].intake_kcal, None);
        assert!(!points[14].updated);
        assert_eq!(points[14].kcal, points[13].kcal);
        assert!(points[14].upper80.unwrap() > points[13].upper80.unwrap());
        assert_eq!(points[14].reference_kcal, Some(9999.0));

        // An explicit complete marker cannot turn an empty day into zero
        // intake; an incomplete marker excludes even a non-empty day.
        tracker_db::summary::set_complete(&conn, "test", "2026-01-15", true).unwrap();
        let marked = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
        assert_eq!(marked[14].intake_kcal, None);
        assert_eq!(marked[13].intake_kcal, Some(2400.0));
        tracker_db::summary::set_complete(&conn, "test", "2026-01-14", false).unwrap();
        let incomplete = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
        assert_eq!(incomplete[13].intake_kcal, None);
        assert_eq!(incomplete[14].intake_kcal, None);
    }

    #[tokio::test]
    async fn weight_chart_summary_and_expenditure_share_latent_weight() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        tracker_db::goals::start_program(
            &mut conn,
            "test-user",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2000.0, 400.0).unwrap(),
        )
        .unwrap();
        for (date, kg) in [("2026-01-01", 80.0), ("2026-01-03", 81.0)] {
            let instant = format!("{date}T12:00:00Z");
            tracker_db::weigh_ins::add(
                &conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: "test-user",
                    measured_at: &instant,
                    local_date: date,
                    time_zone: "UTC",
                    kg,
                },
            )
            .unwrap();
        }
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let fetch = |path: &'static str| {
            let router = router.clone();
            async move {
                let response = router
                    .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                    .await
                    .unwrap();
                serde_json::from_slice::<serde_json::Value>(
                    &to_bytes(response.into_body(), 20000).await.unwrap(),
                )
                .unwrap()
            }
        };
        let weights = fetch("/api/v1/weight-trend?date=2026-01-03").await;
        let expenditure = fetch("/api/v1/expenditure?date=2026-01-03").await;
        let summary = fetch("/api/v1/summary/today?date=2026-01-03").await;
        assert_eq!(weights[2]["kg"], expenditure[2]["trend_kg"]);
        assert_eq!(summary["trend_kg"], weights[2]["kg"]);
        assert!(weights[1]["kg"].as_f64().unwrap() > 0.0);
        assert!(
            expenditure[2]["lower50"].as_f64().unwrap()
                > expenditure[2]["lower80"].as_f64().unwrap()
        );
    }

    #[tokio::test]
    async fn diary_balance_reports_daily_intake_and_rejects_bad_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        let id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Cnf,
                source_id: Some("plain".into()),
                name: "Plain food".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let entry = serde_json::json!({"food_id":id,"portion_id":"100g","quantity":1.25,
            "eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let created = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/diary")
                    .header("content-type", "application/json")
                    .body(Body::from(entry.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::CREATED);
        let get = |uri: &'static str| {
            let router = router.clone();
            async move {
                router
                    .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                    .await
                    .unwrap()
            }
        };
        let ok = get("/api/v1/diary/balance?from=2026-01-01&to=2026-01-31&today=2026-02-01").await;
        assert_eq!(ok.status(), StatusCode::OK);
        let days: serde_json::Value =
            serde_json::from_slice(&to_bytes(ok.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(days[0]["date"], "2026-01-01");
        assert_eq!(days[0]["intake_kcal"], 125.0);
        assert!(days[0]["target_kcal"].is_null());
        assert_eq!(days.as_array().unwrap().len(), 1);
        assert_eq!(
            get("/api/v1/diary/balance?from=2026-02-01&to=2026-01-01")
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            get("/api/v1/diary/balance?from=2026-01-01&to=2026-12-31")
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
    }

    #[tokio::test]
    async fn exposes_label_nutrient_units() {
        let response = nutrient_definitions().await.0;
        assert!(
            response
                .iter()
                .any(|n| n.key == "energy" && n.unit == "kcal")
        );
        assert!(response.iter().any(|n| n.key == "sodium" && n.unit == "mg"));
        assert!(
            response
                .iter()
                .any(|n| n.key == "vitamin_d" && n.unit == "µg")
        );
    }

    #[tokio::test]
    async fn food_without_named_portions_can_be_logged_by_grams() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        let id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Cnf,
                source_id: Some("plain".into()),
                name: "Plain food".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_portion_id"], "1g");
        assert_eq!(detail["default_quantity"], 100.0);
        assert_eq!(detail["portions"][0]["name"], "1 g");
        assert_eq!(detail["portions"][1]["name"], "1 oz");
        assert_eq!(detail["portions"][2]["name"], "100 g");
        let entry = serde_json::json!({"food_id":id,"portion_id":"100g","quantity":1.25,
            "eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/diary")
                    .header("content-type", "application/json")
                    .body(Body::from(entry.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/diary?date=2026-01-01")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let entries: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(entries[0]["grams"], 125.0);
        assert_eq!(entries[0]["food_name"], "Plain food");
        assert_eq!(entries[0]["portion_name"], "100 g");
        assert_eq!(entries[0]["quantity"], 1.25);
        assert_eq!(entries[0]["nutrients"][0]["amount"], 125.0);
        let direct = serde_json::json!({"food_id":id,"portion_id":"1g","quantity":37.0,
            "eaten_at":"2026-01-01T14:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let response = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(dir.path().join("tracker.sqlite")),
            user_id: "test-user".into(),
        })
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/diary")
                .header("content-type", "application/json")
                .body(Body::from(direct.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
        let entries = tracker_db::diary::entries_for_day(&conn, "test-user", "2026-01-01").unwrap();
        assert_eq!(entries[1].grams, 37.0);
        assert_eq!(entries[1].nutrients[0].amount, 37.0);
        drop(conn);
        let ounces = serde_json::json!({"food_id":id,"portion_id":"1oz","quantity":2.0,
            "eaten_at":"2026-01-01T16:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let response = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(dir.path().join("tracker.sqlite")),
            user_id: "test-user".into(),
        })
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/diary")
                .header("content-type", "application/json")
                .body(Body::from(ounces.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
        let entries = tracker_db::diary::entries_for_day(&conn, "test-user", "2026-01-01").unwrap();
        assert_eq!(entries[2].portion_id, "1oz");
        assert!((entries[2].grams - 56.699_046_25).abs() < 1e-9);
        assert!((entries[2].nutrients[0].amount - 56.699_046_25).abs() < 1e-9);
    }

    #[tokio::test]
    async fn food_lookup_and_diary_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        let id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Cnf,
                source_id: Some("banana".into()),
                name: "Banana, raw".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 89.0)],
                portions: vec![foods::NewPortion {
                    name: "1 medium".into(),
                    grams: 118.0,
                    is_label_serving: false,
                }],
                barcodes: vec!["00064100144521".into()],
            },
        )
        .unwrap()
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for (uri, expected) in [
            ("/api/v1/foods/search?q=banana", "Banana, raw"),
            ("/api/v1/foods/barcode/064100144521", "Banana, raw"),
            (&format!("/api/v1/foods/{id}"), "1 medium"),
        ] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 1_000_000).await.unwrap();
            assert!(String::from_utf8_lossy(&body).contains(expected));
        }
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/foods/missing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let conn = tracker_db::open(&dir.path().join("tracker.sqlite")).unwrap();
        let portion_id = foods::portions(&conn, &id).unwrap().remove(0).id;
        drop(conn);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_portion_id"], portion_id);
        let payload = serde_json::json!({
            "food_id": id, "portion_id": portion_id, "quantity": 1.5,
            "eaten_at": "2026-01-01T04:30:00Z", "local_date": "2025-12-31",
            "time_zone": "America/Toronto"
        });
        let mut invalid = payload.clone();
        invalid["portion_id"] = "missing".into();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/diary")
                    .header("content-type", "application/json")
                    .body(Body::from(invalid.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/diary")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        let entry_id = created["id"].as_str().unwrap();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/diary?date=2025-12-31")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let listed: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(listed[0]["grams"], 177.0);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_portion_id"], portion_id);
        assert_eq!(detail["default_quantity"], 1.5);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}?time=23%3A30"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_quantity"], 1.5);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}?time=25%3A00"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/usage?ids={id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let usage: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(usage[&id]["portion_name"], "1 medium");
        assert_eq!(usage[&id]["quantity"], 1.5);
        let amount = serde_json::json!({"portion_id": portion_id, "quantity": 2.0});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/v1/diary/{entry_id}"))
                    .header("content-type", "application/json")
                    .body(Body::from(amount.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/diary?date=2025-12-31")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let listed: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(listed[0]["grams"], 236.0);
        let response = router
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/api/v1/diary/{entry_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    #[test]
    fn local_day_handles_midnight_and_daylight_saving() {
        assert!(valid_local_day(
            "2026-01-01T04:30:00Z",
            "2025-12-31",
            "America/Toronto"
        ));
        assert!(valid_local_day(
            "2026-07-01T03:30:00Z",
            "2026-06-30",
            "America/Toronto"
        ));
        assert!(!valid_local_day(
            "2026-07-01T03:30:00Z",
            "2026-07-01",
            "America/Toronto"
        ));
        assert!(!valid_local_day(
            "2026-01-01T04:30:00Z",
            "2025-12-31",
            "bogus"
        ));
    }

    #[tokio::test]
    async fn check_in_uses_logged_intake_after_fourteen_complete_days() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        tracker_db::profile::save(
            &conn,
            "test-user",
            &tracker_db::profile::Profile {
                formula_sex: "male".into(),
                birth_date: "1990-01-01".into(),
                height_cm: 180.0,
                activity_factor: 1.2,
            },
        )
        .unwrap();
        tracker_db::goals::set_goal(&mut conn, "test-user", 0.0, 1.5, 0.8).unwrap();
        let food_id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Meal".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 2400.0)],
                portions: vec![foods::NewPortion {
                    name: "1 serving".into(),
                    grams: 100.0,
                    is_label_serving: true,
                }],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let portion_id = foods::portions(&conn, &food_id).unwrap().remove(0).id;
        let monday = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        for offset in (1..=14).rev() {
            let day = (monday - Duration::days(offset)).to_string();
            let instant = format!("{day}T12:00:00Z");
            tracker_db::weigh_ins::add(
                &conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: "test-user",
                    measured_at: &instant,
                    local_date: &day,
                    time_zone: "UTC",
                    kg: 80.0,
                },
            )
            .unwrap();
            tracker_db::diary::add_entry(
                &mut conn,
                &tracker_db::diary::NewEntry {
                    user_id: "test-user",
                    food_id: &food_id,
                    portion_id: &portion_id,
                    quantity: 1.0,
                    eaten_at: &instant,
                    local_date: &day,
                    time_zone: "UTC",
                },
            )
            .unwrap();
        }
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/check-ins/2026-01-05")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let target: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert!(target["calories"].as_f64().unwrap() > 2000.0);
        assert!(target["calories"].as_f64().unwrap() < 2400.0);
    }

    #[tokio::test]
    async fn monday_check_in_seeds_targets_from_profile() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        tracker_db::profile::save(
            &conn,
            "test-user",
            &tracker_db::profile::Profile {
                formula_sex: "male".into(),
                birth_date: "1990-01-01".into(),
                height_cm: 180.0,
                activity_factor: 1.2,
            },
        )
        .unwrap();
        tracker_db::goals::set_goal(&mut conn, "test-user", -0.5, 1.5, 0.8).unwrap();
        tracker_db::weigh_ins::add(
            &conn,
            &tracker_db::weigh_ins::NewWeighIn {
                user_id: "test-user",
                measured_at: "2026-01-04T12:00:00Z",
                local_date: "2026-01-04",
                time_zone: "UTC",
                kg: 80.0,
            },
        )
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/check-ins/2026-01-06")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/check-ins/2026-01-05")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let target: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(target["calories"], 1550.0);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/targets/2026-01-07")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["week_start"], "2026-01-05");
        assert_eq!(saved["calories"], 1550.0);
    }

    #[tokio::test]
    async fn historical_targets_keep_weekday_variation() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        for (weekday, calories) in [(0, 2000.0), (1, 2200.0)] {
            tracker_db::historical_targets::save(
                &conn,
                "test-user",
                &tracker_db::historical_targets::HistoricalTarget {
                    program_date: "2026-01-05".into(),
                    weekday,
                    calories,
                    fat_g: 60.0,
                    protein_g: 120.0,
                    carbohydrate_g: 245.0,
                    expenditure_kcal: Some(2500.0),
                },
            )
            .unwrap();
        }
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for (date, calories) in [("2026-01-05", 2000.0), ("2026-01-06", 2200.0)] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/api/v1/targets/{date}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let target: serde_json::Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap())
                    .unwrap();
            assert_eq!(target["calories"], calories);
            assert_eq!(target["source"], "import");
            assert!(target["fibre_g"].is_null());
        }
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/targets/2026-01-13")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn goal_endpoint_and_missing_targets() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({"rate_kg_week":-0.5, "protein_g_kg":1.5, "fat_g_kg":0.8,
            "started_on":"2026-01-01", "prior_mean":2400.0, "prior_sd":400.0});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/goal")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/goal")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["rate_kg_week"], -0.5);
        assert_eq!(saved["prior_mean"], 2400.0);
        let percent = serde_json::json!({"rate_percent_week":-0.5, "protein_g_kg":1.5, "fat_g_kg":0.8,
            "started_on":"2026-02-01", "prior_mean":2300.0, "prior_sd":350.0});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/goal")
                    .header("content-type", "application/json")
                    .body(Body::from(percent.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/goal")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["rate_percent_week"], -0.5);
        assert!(saved["rate_kg_week"].is_null());
        assert_eq!(saved["prior_mean"], 2300.0);
        assert_eq!(saved["started_on"], "2026-02-01");
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/targets/2026-01-06")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn weight_unit_preference_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/preferences")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let initial: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(initial["weight_unit"], "kg");
        assert_eq!(initial["diary_show_all_hours"], false);
        assert_eq!(initial["diary_start_hour"], 0);
        assert_eq!(initial["diary_end_hour"], 23);
        let response = router.clone().oneshot(
            Request::builder().method("PUT").uri("/api/v1/preferences")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"weight_unit":"kg","diary_show_all_hours":true,"diary_start_hour":7,"diary_end_hour":0}"#)).unwrap()
        ).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/preferences")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"weight_unit":"lb"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/preferences")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["weight_unit"], "lb");
        assert_eq!(saved["diary_show_all_hours"], true);
        assert_eq!(saved["diary_start_hour"], 7);
        assert_eq!(saved["diary_end_hour"], 0);
    }

    #[tokio::test]
    async fn diary_hour_range_validates_and_updates_individual_endpoints() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for (payload, status) in [
            (
                r#"{"weight_unit":"kg","diary_start_hour":7}"#,
                StatusCode::NO_CONTENT,
            ),
            (
                r#"{"weight_unit":"kg","diary_end_hour":0}"#,
                StatusCode::NO_CONTENT,
            ),
            (
                r#"{"weight_unit":"lb","diary_start_hour":24}"#,
                StatusCode::BAD_REQUEST,
            ),
            (
                r#"{"weight_unit":"lb","diary_end_hour":24}"#,
                StatusCode::BAD_REQUEST,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri("/api/v1/preferences")
                        .header("content-type", "application/json")
                        .body(Body::from(payload))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status);
        }
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/preferences")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["diary_start_hour"], 7);
        assert_eq!(saved["diary_end_hour"], 0);
        assert_eq!(saved["weight_unit"], "kg");
    }

    #[tokio::test]
    async fn profile_can_be_revised() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/profile")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let payload = serde_json::json!({"formula_sex":"female", "birth_date":"1990-01-01",
            "height_cm":165.0, "activity_factor":1.3});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/profile")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/profile")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["height_cm"], 165.0);
    }

    #[test]
    fn formats_only_uppercase_usda_names_for_display() {
        assert_eq!(
            display_name("EGG, CHICKEN, RAW", "usda"),
            "Egg, Chicken, Raw"
        );
        assert_eq!(display_name("SOURDOUGH-BREAD", "usda"), "Sourdough-Bread");
        assert_eq!(
            display_name("Kellogg's Corn Flakes", "off"),
            "Kellogg's Corn Flakes"
        );
        assert_eq!(display_name("iPhone BAR", "usda"), "iPhone BAR");
    }

    #[tokio::test]
    async fn barcode_miss_is_cached_from_open_food_facts() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        tracker_db::open(&database).unwrap();
        let state = Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        };
        let remote = Router::new().route(
            "/api/v2/product/06407014.json",
            get(|| async {
                Json(serde_json::json!({"status":1,"product":{
                    "code":"06407014","product_name":"All-Bran Buds","brands":"Kellogg's",
                    "serving_size":"1 serving (30 g)","serving_quantity":30,
                    "nutriments":{"energy-kcal_100g":250,"sodium_100g":0.2}
                }}))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api/v2/product", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, remote).await.unwrap() });
        let result = barcode_with_source(state.clone(), "06407014".into(), &base)
            .await
            .unwrap()
            .0;
        assert_eq!(result[0].name, "All-Bran Buds");
        server.abort();
        let cached = barcode_with_source(state, "06407014".into(), &base)
            .await
            .unwrap()
            .0;
        assert_eq!(
            cached[0].id, result[0].id,
            "second lookup must not use the network"
        );
    }

    #[tokio::test]
    async fn custom_food_can_be_found_by_barcode() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::OpenFoodFacts,
                source_id: Some("027000612323".into()),
                name: "Incorrect bar".into(),
                brand: None,
                aliases: None,
                nutrients: vec![],
                portions: vec![],
                barcodes: vec!["00027000612323".into()],
            },
        )
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({"name":"Protein bar", "brand":"Example",
            "nutrients":{"energy":200,"protein":20},
            "portions":[{"name":"1 bar","grams":40,"is_label_serving":true}],
            "barcodes":["027000612323"]});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/custom-foods")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/foods/barcode/027000612323")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let found: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(found[0]["name"], "Protein bar");
        assert_eq!(found[1]["name"], "Incorrect bar");
    }

    #[test]
    fn recipe_source_validation_rejects_unsafe_links_and_images() {
        let mut payload =
            serde_json::json!({"name":"Recipe","cooked_grams":100,"servings":1,"ingredients":[]});
        assert!(
            validate_recipe_source(&serde_json::from_value::<NewRecipe>(payload.clone()).unwrap())
                .is_ok()
        );
        for source in [
            serde_json::json!({"kind":"url","url":"javascript:alert(1)"}),
            serde_json::json!({"kind":"url","url":"https://user:password@example.com/recipe"}),
            serde_json::json!({"kind":"photo","image":"data:image/svg+xml;base64,PHN2Zz4="}),
            serde_json::json!({"kind":"photo","image":"data:image/png;base64,bm90IGEgcGhvdG8="}),
        ] {
            payload["import_source"] = source;
            assert!(
                validate_recipe_source(
                    &serde_json::from_value::<NewRecipe>(payload.clone()).unwrap()
                )
                .is_err()
            );
        }
        payload["import_source"] = serde_json::Value::Null;
        payload["ingredients"] = serde_json::json!([{"food_id":"food","portion_id":"1g","quantity":100,
            "source":{"text":"100 g flour","grams":-1}}]);
        assert!(
            validate_recipe_source(&serde_json::from_value::<NewRecipe>(payload).unwrap()).is_err()
        );
    }

    #[tokio::test]
    async fn recipe_can_be_created_and_searched_as_a_food() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        let ingredient = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Cnf,
                source_id: Some("ingredient".into()),
                name: "Carrot".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 40.0)],
                portions: vec![foods::NewPortion {
                    name: "1 medium".into(),
                    grams: 100.0,
                    is_label_serving: false,
                }],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let portion = foods::portions(&conn, &ingredient).unwrap().remove(0).id;
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({ "name":"Carrot soup", "cooked_grams":200.0,
            "servings":2.0, "item_yield":{"label":"cup","count":4.0},
            "import_source":{"kind":"url","url":"https://example.com/carrot-soup"},
            "ingredients":[{"food_id":ingredient,"portion_id":portion,"quantity":2.0,
                "source":{"text":"2 medium carrots (200 g)","grams":200.0}}] });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/recipes")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        let id = created["id"].as_str().unwrap();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/recipes/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let recipe: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(recipe["item_yield"]["label"], "cup");
        assert_eq!(recipe["item_yield"]["count"], 4.0);
        assert_eq!(
            recipe["import_source"]["url"],
            "https://example.com/carrot-soup"
        );
        assert_eq!(
            recipe["ingredients"][0]["source"]["text"],
            "2 medium carrots (200 g)"
        );
        assert_eq!(recipe["ingredients"][0]["source"]["grams"], 200.0);
        assert_eq!(recipe["ingredients"][0]["nutrients"]["energy"], 40.0);
        assert!(recipe["ingredients"][0]["nutrients"]["fat"].is_null());
        for (url, expected) in [
            ("javascript:alert(1)", StatusCode::BAD_REQUEST),
            (
                " https://example.com/manual-reference ",
                StatusCode::NO_CONTENT,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri(format!("/api/v1/recipes/{id}/reference-url"))
                        .header("content-type", "application/json")
                        .body(Body::from(serde_json::json!({"url":url}).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
        // Cookbook provenance can exceed Axum's default 2 MiB body limit.
        use base64::Engine;
        let mut bytes = vec![0; 1_600_000];
        bytes[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        let image = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        );
        let mut photo_payload = payload.clone();
        photo_payload["import_source"] = serde_json::json!({"kind":"photo","image":image});
        photo_payload["revise_history"] = serde_json::json!(false);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/v1/recipes/{id}"))
                    .header("content-type", "application/json")
                    .body(Body::from(photo_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/recipes/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let photo: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 3_000_000).await.unwrap())
                .unwrap();
        assert_eq!(photo["import_source"]["image"], image);
        assert_eq!(
            photo["reference_url"],
            "https://example.com/manual-reference"
        );
        assert_eq!(
            photo["ingredients"][0]["source"]["text"],
            "2 medium carrots (200 g)"
        );
        let response = router
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["portions"][0]["grams"], 100.0);
        assert_eq!(detail["portions"][1]["name"], "1 cup");
        assert_eq!(detail["portions"][1]["grams"], 50.0);
        assert_eq!(detail["nutrients"][0]["amount_per_100g"], 40.0);
    }

    #[tokio::test]
    async fn widget_summary_uses_phone_date() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        tracker_db::weigh_ins::add(
            &conn,
            &tracker_db::weigh_ins::NewWeighIn {
                user_id: "test-user",
                measured_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
                kg: 80.0,
            },
        )
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/summary/today?date=2026-01-02")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(body["date"], "2026-01-02");
        assert_eq!(body["trend_kg"], 80.0);
        assert_eq!(body["diary"]["logged"], false);
        assert!(body["target"].is_null());
    }

    #[tokio::test]
    async fn daily_summary_respects_incomplete_markers() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let uri = "/api/v1/summary/2026-01-01";
        let response = router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(body["logged"], false);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/logged-days/2026-01-01")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"complete":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(body["logged"], false);
        assert_eq!(body["entry_count"], 0);
    }

    #[tokio::test]
    async fn weigh_in_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({"measured_at":"2026-01-01T04:30:00Z",
            "local_date":"2025-12-31", "time_zone":"America/Toronto", "kg":80.2});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/weigh-ins")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        let entry_id = created["id"].as_str().unwrap();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/weigh-ins")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let listed: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(listed[0]["local_date"], "2025-12-31");
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/weight-trend")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let trend: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(trend[0]["date"], "2025-12-31");
        assert_eq!(trend[0]["kg"], 80.2);
        let response = router
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/api/v1/weigh-ins/{entry_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }
}
