//! Timestamped diary entries with immutable nutrient snapshots.

use crate::foods::{self, GRAMS_1_ID, GRAMS_100_ID, OUNCES_1_ID};
use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use uuid::Uuid;

#[derive(Debug)]
pub struct NewEntry<'a> {
    pub user_id: &'a str,
    pub food_id: &'a str,
    pub portion_id: &'a str,
    pub quantity: f64,
    pub eaten_at: &'a str,
    pub local_date: &'a str,
    pub time_zone: &'a str,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Entry {
    pub id: String,
    pub food_id: String,
    pub food_name: String,
    pub is_recipe: bool,
    pub recipe_modified: bool,
    pub can_share: bool,
    pub brand: Option<String>,
    pub portion_id: String,
    pub portion_name: String,
    pub quantity: f64,
    pub grams: f64,
    pub eaten_at: String,
    pub local_date: String,
    pub time_zone: String,
    pub nutrients: Vec<EntryNutrient>,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct EntryNutrient {
    pub key: String,
    pub amount: f64,
}

/// Record the amount and the food's current nutrients in one transaction.
/// The portion must belong to the selected food; editing that food later
/// cannot change previously logged nutrient amounts.
pub fn add_entry(conn: &mut Connection, entry: &NewEntry<'_>) -> Result<String> {
    if !entry.quantity.is_finite()
        || entry.quantity <= 0.0
        || entry.eaten_at.is_empty()
        || entry.local_date.is_empty()
        || entry.time_zone.is_empty()
    {
        return Err(Error::InvalidParameterName(
            "entry amount or timestamp".into(),
        ));
    }
    let tx = conn.transaction()?;
    if !foods::available_to(&tx, entry.user_id, entry.food_id)? {
        return Err(Error::InvalidParameterName(
            "food is not available to this user".into(),
        ));
    }
    let portion_grams = foods::grams_per_portion(&tx, entry.food_id, entry.portion_id)?;
    let grams = tracker_core::portions::portion_grams(portion_grams, entry.quantity)
        .filter(|g| *g > 0.0)
        .ok_or_else(|| Error::InvalidParameterName("quantity".into()))?;
    let id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO log_entries (id, user_id, food_id, portion_id, quantity, grams, eaten_at, local_date, time_zone)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, entry.user_id, entry.food_id,
            (![GRAMS_100_ID, GRAMS_1_ID, OUNCES_1_ID].contains(&entry.portion_id)).then_some(entry.portion_id), entry.quantity, grams,
            entry.eaten_at, entry.local_date, entry.time_zone])?;
    tx.execute(
        "INSERT INTO log_nutrients (entry_id, nutrient_key, amount)
         SELECT ?1, nutrient_key, amount_per_100g * ?2 / 100.0
         FROM food_nutrients WHERE food_id = ?3",
        params![id, grams, entry.food_id],
    )?;
    tx.commit()?;
    Ok(id)
}

/// Earliest live diary day through the inclusive report boundary.
pub fn first_date_through(
    conn: &Connection,
    user_id: &str,
    through: &str,
) -> Result<Option<String>> {
    conn.query_row(
        "SELECT min(local_date) FROM log_entries WHERE user_id=?1 AND deleted_at IS NULL AND local_date<=?2",
        params![user_id, through], |row| row.get(0))
}

/// Distinct live diary dates, optionally bounded by an inclusive range.
pub fn dates(conn: &Connection, user_id: &str, range: Option<(&str, &str)>) -> Result<Vec<String>> {
    let (from, to) = range.map_or((None, None), |(from, to)| (Some(from), Some(to)));
    conn.prepare_cached(
        "SELECT DISTINCT local_date FROM log_entries
         WHERE user_id=?1 AND deleted_at IS NULL
         AND (?2 IS NULL OR local_date BETWEEN ?2 AND ?3) ORDER BY local_date",
    )?
    .query_map(params![user_id, from, to], |row| row.get(0))?
    .collect()
}

pub fn entries_for_day(conn: &Connection, user_id: &str, local_date: &str) -> Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = conn
        .prepare_cached(
            "SELECT e.id, e.food_id, f.name, f.brand, e.portion_id,
                COALESCE(p.name, '100 g'), e.quantity, e.grams,
                e.eaten_at, e.local_date, e.time_zone, f.source='recipe',
                EXISTS(SELECT 1 FROM recipes r WHERE r.food_id=e.food_id AND r.original_recipe_food_id IS NOT NULL)
         FROM log_entries e JOIN foods f ON f.id = e.food_id
         LEFT JOIN portions p ON p.id = e.portion_id
         WHERE e.user_id = ?1 AND e.local_date = ?2 AND e.deleted_at IS NULL
         ORDER BY e.eaten_at, e.id",
        )?
        .query_map(params![user_id, local_date], |row| {
            let stored_id: Option<String> = row.get(4)?;
            let quantity: f64 = row.get(6)?;
            let grams: f64 = row.get(7)?;
            let portion_id =
                stored_id.unwrap_or_else(|| foods::virtual_portion(grams, quantity).into());
            let portion_name = match portion_id.as_str() {
                GRAMS_1_ID => "1 g".into(),
                OUNCES_1_ID => "1 oz".into(),
                _ => row.get(5)?,
            };
            Ok(Entry {
                id: row.get(0)?,
                food_id: row.get(1)?,
                food_name: row.get(2)?,
                is_recipe: row.get(11)?,
                recipe_modified: row.get(12)?,
                can_share: crate::sharing::eligible(conn, user_id, &row.get::<_,String>(1)?)?,
                brand: row.get(3)?,
                portion_id,
                portion_name,
                quantity,
                grams,
                eaten_at: row.get(8)?,
                local_date: row.get(9)?,
                time_zone: row.get(10)?,
                nutrients: vec![],
            })
        })?
        .collect::<Result<_>>()?;
    let mut by_id = std::collections::HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        by_id.insert(entry.id.clone(), index);
    }
    let mut stmt = conn.prepare_cached(
        "SELECT n.entry_id, n.nutrient_key, n.amount FROM log_nutrients n
         JOIN log_entries e ON e.id=n.entry_id
         JOIN nutrients r ON r.key=n.nutrient_key
         WHERE e.user_id=?1 AND e.local_date=?2 AND e.deleted_at IS NULL
         ORDER BY r.display_order",
    )?;
    let rows = stmt.query_map(params![user_id, local_date], |row| {
        Ok((
            row.get::<_, String>(0)?,
            EntryNutrient {
                key: row.get(1)?,
                amount: row.get(2)?,
            },
        ))
    })?;
    for row in rows {
        let (id, nutrient) = row?;
        if let Some(&index) = by_id.get(&id) {
            entries[index].nutrients.push(nutrient);
        }
    }
    Ok(entries)
}

/// Change an entry's portion or quantity without re-reading the food's
/// current nutrient profile. Scale its historical snapshot by mass instead.
/// Returns false when the entry is absent or belongs to another user.
pub fn update_amount(
    conn: &mut Connection,
    user_id: &str,
    id: &str,
    portion_id: &str,
    quantity: f64,
) -> Result<bool> {
    if !quantity.is_finite() || quantity <= 0.0 {
        return Err(Error::InvalidParameterName("quantity".into()));
    }
    let tx = conn.transaction()?;
    let entry: Option<(String, f64)> = tx.query_row(
        "SELECT food_id, grams FROM log_entries WHERE id = ?1 AND user_id = ?2 AND deleted_at IS NULL",
        params![id, user_id], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
    let Some((food_id, old_grams)) = entry else {
        return Ok(false);
    };
    let grams_per_portion = foods::grams_per_portion(&tx, &food_id, portion_id)?;
    let grams = tracker_core::portions::portion_grams(grams_per_portion, quantity)
        .filter(|g| *g > 0.0)
        .ok_or_else(|| Error::InvalidParameterName("quantity".into()))?;
    tx.execute(
        "UPDATE log_entries SET portion_id = ?1, quantity = ?2, grams = ?3,
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?4",
        params![
            (![GRAMS_100_ID, GRAMS_1_ID, OUNCES_1_ID].contains(&portion_id)).then_some(portion_id),
            quantity,
            grams,
            id
        ],
    )?;
    tx.execute(
        "UPDATE log_nutrients SET amount = amount * ?1 / ?2 WHERE entry_id = ?3",
        params![grams, old_grams, id],
    )?;
    tx.commit()?;
    Ok(true)
}

#[derive(Debug, serde::Serialize)]
pub struct LastUsed {
    pub eaten_at: String,
    pub local_date: String,
    pub time_zone: String,
    pub portion_id: String,
    pub portion_name: String,
    pub quantity: f64,
    pub grams: f64,
}

/// Minutes on the recorded local clock, not the server's clock or UTC.
pub fn local_minute(timestamp: &str, zone: &str) -> Option<u16> {
    use chrono::Timelike;
    let instant = chrono::DateTime::parse_from_rfc3339(timestamp).ok()?;
    let zone: chrono_tz::Tz = zone.parse().ok()?;
    let local = instant.with_timezone(&zone);
    Some((local.hour() * 60 + local.minute()) as u16)
}

pub fn clock_minute(time: &str) -> Option<u16> {
    if time.len() != 5 || time.as_bytes()[2] != b':' {
        return None;
    }
    let hour: u16 = time.get(..2)?.parse().ok()?;
    let minute: u16 = time.get(3..)?.parse().ok()?;
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

pub fn clock_distance(a: u16, b: u16) -> u16 {
    let distance = a.abs_diff(b);
    distance.min(1440 - distance)
}

/// Counts include imported diary entries, but never deleted entries or
/// another user's history. Midnight wraps, so 23:30 is near 00:30.
pub fn time_use_counts(
    conn: &Connection,
    user_id: &str,
    minute: u16,
) -> Result<std::collections::BTreeMap<String, u64>> {
    let mut counts = std::collections::BTreeMap::<String, u64>::new();
    let mut stmt = conn.prepare_cached("SELECT food_id,eaten_at,time_zone FROM log_entries WHERE user_id=?1 AND deleted_at IS NULL")?;
    let rows = stmt.query_map([user_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (food, timestamp, zone) = row?;
        if local_minute(&timestamp, &zone).is_some_and(|used| clock_distance(used, minute) <= 120) {
            *counts.entry(food).or_default() += 1;
        }
    }
    Ok(counts)
}

#[derive(Clone, Copy)]
pub struct UsageQuery<'a> {
    pub user_id: &'a str,
    pub food_id: &'a str,
    pub minute: Option<u16>,
}

impl<'a> UsageQuery<'a> {
    pub fn latest(user_id: &'a str, food_id: &'a str) -> Self {
        Self {
            user_id,
            food_id,
            minute: None,
        }
    }
}

/// Prefer nearby meal-time use, otherwise latest. Amount and measure always
/// come from one recorded entry, using that entry's saved local time zone.
pub fn last_used(conn: &Connection, input: &UsageQuery<'_>) -> Result<Option<LastUsed>> {
    let UsageQuery {
        user_id,
        food_id,
        minute,
    } = *input;
    let mut stmt = conn.prepare_cached(
        "SELECT e.eaten_at,e.local_date,e.time_zone,e.portion_id,p.name,e.quantity,e.grams
         FROM log_entries e LEFT JOIN portions p ON p.id=e.portion_id
         WHERE e.user_id=?1 AND e.food_id=?2 AND e.deleted_at IS NULL
         ORDER BY julianday(e.eaten_at) DESC,e.id DESC",
    )?;
    let rows = stmt.query_map(params![user_id, food_id], |row| {
        let quantity = row.get(5)?;
        let grams = row.get(6)?;
        let portion_id = row
            .get::<_, Option<String>>(3)?
            .unwrap_or_else(|| foods::virtual_portion(grams, quantity).into());
        let portion_name = match portion_id.as_str() {
            GRAMS_1_ID => "1 g".into(),
            OUNCES_1_ID => "1 oz".into(),
            _ => row
                .get::<_, Option<String>>(4)?
                .unwrap_or_else(|| "100 g".into()),
        };
        Ok(LastUsed {
            eaten_at: row.get(0)?,
            local_date: row.get(1)?,
            time_zone: row.get(2)?,
            portion_id,
            portion_name,
            quantity,
            grams,
        })
    })?;
    let mut latest = None;
    for row in rows {
        let usage = row?;
        if minute.is_none_or(|minute| {
            local_minute(&usage.eaten_at, &usage.time_zone)
                .is_some_and(|used| clock_distance(used, minute) <= 120)
        }) {
            return Ok(Some(usage));
        }
        if latest.is_none() {
            latest = Some(usage);
        }
    }
    Ok(latest)
}

/// A food in the user's recent diary, and whether it was eaten near the
/// requested clock time.
#[derive(Debug, PartialEq)]
pub struct RecentFood {
    pub food: foods::FoodSummary,
    pub near_time: bool,
}

/// Recent foods for quick re-logging: foods eaten within an hour of
/// `minute` (on each entry's own local clock) during the past week come
/// first, most often eaten first; then any other food eaten in the past
/// three days, likewise. Ties go to the most recently eaten. Only live
/// foods still visible to the user are offered.
pub fn recent_foods(
    conn: &Connection,
    user_id: &str,
    now: chrono::DateTime<chrono::Utc>,
    minute: u16,
    limit: usize,
) -> Result<Vec<RecentFood>> {
    let since = |days| {
        (now - chrono::Duration::days(days)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    };
    let mut stmt = conn.prepare_cached(
        "SELECT f.id,f.name,f.brand,f.source,e.eaten_at,e.time_zone,
                julianday(e.eaten_at) >= julianday(?3)
         FROM log_entries e JOIN foods f ON f.id=e.food_id
         WHERE e.user_id=?1 AND e.deleted_at IS NULL AND f.deleted_at IS NULL
           AND (f.user_id IS NULL OR f.user_id=?1)
           AND julianday(e.eaten_at) >= julianday(?2)
         ORDER BY julianday(e.eaten_at) DESC,e.id DESC",
    )?;
    let rows = stmt.query_map(params![user_id, since(7), since(3)], |row| {
        Ok((
            foods::FoodSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                brand: row.get(2)?,
                source: row.get(3)?,
            },
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, bool>(6)?,
        ))
    })?;
    // (food, eaten near the time, near-time count, past-three-days count),
    // in order of most recent use.
    let mut tallies: Vec<(foods::FoodSummary, u32, u32)> = Vec::new();
    for row in rows {
        let (food, eaten_at, zone, within_days) = row?;
        let near =
            local_minute(&eaten_at, &zone).is_some_and(|used| clock_distance(used, minute) <= 60);
        if !near && !within_days {
            continue;
        }
        let index = match tallies.iter().position(|(seen, ..)| seen.id == food.id) {
            Some(index) => index,
            None => {
                tallies.push((food, 0, 0));
                tallies.len() - 1
            }
        };
        tallies[index].1 += u32::from(near);
        tallies[index].2 += u32::from(within_days);
    }
    let mut recent: Vec<_> = tallies
        .into_iter()
        .enumerate()
        .map(|(recency, (food, near, within_days))| {
            let near_time = near > 0;
            let count = if near_time { near } else { within_days };
            (std::cmp::Reverse((near_time, count)), recency, food)
        })
        .collect();
    // Stable sort: equal tallies keep their recency order.
    recent.sort_by_key(|(rank, recency, _)| (*rank, *recency));
    Ok(recent
        .into_iter()
        .take(limit)
        .map(|(std::cmp::Reverse((near_time, _)), _, food)| RecentFood { food, near_time })
        .collect())
}

/// Replace food and nutrients in place, preserving timestamp and local day.
pub fn replace_food(
    conn: &mut Connection,
    user_id: &str,
    id: &str,
    food_id: &str,
    portion_id: &str,
    quantity: f64,
) -> Result<bool> {
    if !quantity.is_finite() || quantity <= 0.0 {
        return Err(Error::InvalidParameterName("quantity".into()));
    }
    let tx = conn.transaction()?;
    let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM log_entries WHERE id=?1 AND user_id=?2 AND deleted_at IS NULL)", params![id,user_id], |row| row.get(0))?;
    if !exists {
        return Ok(false);
    }
    let available = foods::available_to(&tx, user_id, food_id)?;
    if !available {
        return Err(Error::InvalidParameterName("food".into()));
    }
    let grams = tracker_core::portions::portion_grams(
        foods::grams_per_portion(&tx, food_id, portion_id)?,
        quantity,
    )
    .filter(|g| *g > 0.0)
    .ok_or_else(|| Error::InvalidParameterName("quantity".into()))?;
    tx.execute("UPDATE log_entries SET food_id=?1,portion_id=?2,quantity=?3,grams=?4,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?5",
        params![food_id,(![GRAMS_100_ID,GRAMS_1_ID,OUNCES_1_ID].contains(&portion_id)).then_some(portion_id),quantity,grams,id])?;
    tx.execute("DELETE FROM log_nutrients WHERE entry_id=?1", [id])?;
    tx.execute("INSERT INTO log_nutrients(entry_id,nutrient_key,amount) SELECT ?1,nutrient_key,amount_per_100g*?2/100.0 FROM food_nutrients WHERE food_id=?3", params![id,grams,food_id])?;
    tx.commit()?;
    Ok(true)
}

/// Move or duplicate a selection atomically, preserving the recorded nutrient
/// snapshots even if the underlying foods have changed since logging.
/// Returns false if any selected entry is missing or belongs to another user.
#[derive(Clone, Copy)]
pub enum TransferTimes<'a> {
    Uniform(&'a str),
    PerEntry(&'a [String]),
}

#[derive(Clone, Copy)]
pub enum TransferAction {
    Move,
    Copy,
}

pub struct TransferInput<'a> {
    pub user_id: &'a str,
    pub ids: &'a [String],
    pub times: TransferTimes<'a>,
    pub local_date: &'a str,
    pub time_zone: &'a str,
    pub action: TransferAction,
}

/// Atomic move/copy preserves snapshots and individual destination instants.
pub fn transfer_entries(conn: &mut Connection, input: &TransferInput<'_>) -> Result<bool> {
    let user_id = input.user_id;
    let ids = input.ids;
    let local_date = input.local_date;
    let time_zone = input.time_zone;
    let copy = matches!(input.action, TransferAction::Copy);
    let repeated;
    let eaten_ats = match input.times {
        TransferTimes::Uniform(time) => {
            repeated = vec![time.to_owned(); ids.len()];
            repeated.as_slice()
        }
        TransferTimes::PerEntry(times) => times,
    };
    if !valid_batch(ids) || ids.len() != eaten_ats.len() {
        return Err(Error::InvalidParameterName("entry ids".into()));
    }
    let tx = conn.transaction()?;
    for id in ids {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM log_entries WHERE id=?1 AND user_id=?2 AND deleted_at IS NULL)",
            params![id, user_id],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(false);
        }
    }
    for (id, eaten_at) in ids.iter().zip(eaten_ats) {
        if copy {
            let new_id = Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO log_entries (id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
                 SELECT ?1,user_id,food_id,portion_id,quantity,grams,?2,?3,?4 FROM log_entries WHERE id=?5",
                params![new_id, eaten_at, local_date, time_zone, id],
            )?;
            tx.execute(
                "INSERT INTO log_nutrients (entry_id,nutrient_key,amount)
                 SELECT ?1,nutrient_key,amount FROM log_nutrients WHERE entry_id=?2",
                params![new_id, id],
            )?;
        } else {
            tx.execute(
                "UPDATE log_entries SET eaten_at=?1,local_date=?2,time_zone=?3,
                 updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?4",
                params![eaten_at, local_date, time_zone, id],
            )?;
        }
    }
    tx.commit()?;
    Ok(true)
}

/// A batch of 1-500 distinct entry IDs.
fn valid_batch(ids: &[String]) -> bool {
    !ids.is_empty()
        && ids.len() <= 500
        && ids.iter().collect::<std::collections::HashSet<_>>().len() == ids.len()
}

/// Undo deletions: clear this user's tombstones on `ids`, all or nothing.
/// Returns false, restoring none, if any entry is missing or not deleted.
pub fn restore_entries(conn: &mut Connection, user_id: &str, ids: &[String]) -> Result<bool> {
    if !valid_batch(ids) {
        return Err(Error::InvalidParameterName("entry ids".into()));
    }
    let tx = conn.transaction()?;
    let mut restored = 0;
    for id in ids {
        restored += tx.execute(
            "UPDATE log_entries SET deleted_at = NULL,
            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            WHERE id = ?1 AND user_id = ?2 AND deleted_at IS NOT NULL",
            params![id, user_id],
        )?;
    }
    if restored != ids.len() {
        return Ok(false);
    }
    tx.commit()?;
    Ok(true)
}

/// Tombstone an entry belonging to this user; return whether one was found.
pub fn delete_entry(conn: &Connection, user_id: &str, id: &str) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE log_entries SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?1 AND user_id = ?2 AND deleted_at IS NULL",
        params![id, user_id],
    )? != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        foods::{self, NewFood, NewPortion},
        open_in_memory,
    };
    use tracker_core::food::FoodSource;

    #[test]
    fn usage_is_chronological_not_insertion_order() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('user');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('first','user','food',1,100,'2026-01-02T10:00:00Z','2026-01-02','UTC'),
                   ('later-insert','user','food',1,100,'2026-01-01T10:00:00Z','2026-01-01','UTC');",
        )
        .unwrap();
        assert_eq!(
            last_used(&conn, &UsageQuery::latest("user", "food"))
                .unwrap()
                .unwrap()
                .local_date,
            "2026-01-02"
        );
        assert_eq!(
            dates(&conn, "user", None).unwrap(),
            vec!["2026-01-01", "2026-01-02"]
        );
        assert_eq!(
            dates(&conn, "user", Some(("2026-01-02", "2026-01-02"))).unwrap(),
            vec!["2026-01-02"]
        );
        assert!(dates(&conn, "other", None).unwrap().is_empty());
        assert_eq!(
            first_date_through(&conn, "user", "2026-01-02").unwrap(),
            Some("2026-01-01".into())
        );
        assert_eq!(
            first_date_through(&conn, "user", "2026-01-01").unwrap(),
            Some("2026-01-01".into())
        );
        assert_eq!(
            first_date_through(&conn, "user", "2025-12-31").unwrap(),
            None
        );
        assert_eq!(
            first_date_through(&conn, "other", "2026-01-02").unwrap(),
            None
        );
        delete_entry(&conn, "user", "first").unwrap();
        assert_eq!(dates(&conn, "user", None).unwrap(), vec!["2026-01-01"]);
        assert_eq!(
            last_used(&conn, &UsageQuery::latest("user", "food"))
                .unwrap()
                .unwrap()
                .local_date,
            "2026-01-01"
        );
        delete_entry(&conn, "user", "later-insert").unwrap();
        assert_eq!(
            first_date_through(&conn, "user", "2026-01-02").unwrap(),
            None
        );
    }

    #[test]
    fn restoring_deleted_entries_is_owner_scoped_and_all_or_nothing() {
        let mut conn = open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('a','user','food',1,100,'2026-01-02T10:00:00Z','2026-01-02','UTC'),
                   ('b','user','food',1,100,'2026-01-02T11:00:00Z','2026-01-02','UTC'),
                   ('live','user','food',1,100,'2026-01-02T12:00:00Z','2026-01-02','UTC'),
                   ('theirs','other','food',1,100,'2026-01-02T12:00:00Z','2026-01-02','UTC');",
        )
        .unwrap();
        for (user, id) in [("user", "a"), ("user", "b"), ("other", "theirs")] {
            assert!(delete_entry(&conn, user, id).unwrap());
        }
        let ids = |list: &[&str]| list.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let live = |conn: &Connection| {
            entries_for_day(conn, "user", "2026-01-02")
                .unwrap()
                .into_iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>()
        };
        // A live, foreign or unknown entry aborts the whole batch.
        for batch in [&["a", "live"][..], &["a", "theirs"], &["a", "missing"]] {
            assert!(!restore_entries(&mut conn, "user", &ids(batch)).unwrap());
            assert_eq!(live(&conn), vec!["live"]);
        }
        for batch in [&[][..], &["a", "a"]] {
            assert!(restore_entries(&mut conn, "user", &ids(batch)).is_err());
        }
        assert!(restore_entries(&mut conn, "user", &ids(&["a", "b"])).unwrap());
        assert_eq!(live(&conn), vec!["a", "b", "live"]);
        assert!(!restore_entries(&mut conn, "user", &ids(&["a"])).unwrap());
    }

    #[test]
    fn recent_foods_put_this_hour_first_then_the_last_three_days() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,source,name) VALUES ('oats','custom','Oats'),('milk','custom','Milk'),
                ('tea','custom','Tea'),('apple','custom','Apple'),('cake','custom','Cake'),
                ('soup','custom','Soup'),('gone','custom','Gone');
            INSERT INTO foods(id,source,name,user_id) VALUES ('private','custom','Private','other');
            UPDATE foods SET deleted_at='2026-01-01' WHERE id='gone';
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('o1','user','oats',1,40,'2026-01-08T12:30:00Z','2026-01-08','UTC'),
                   ('o2','user','oats',1,40,'2026-01-06T12:30:00Z','2026-01-06','UTC'),
                   ('o3','user','oats',1,40,'2026-01-04T12:30:00Z','2026-01-04','UTC'),
                   ('m1','user','milk',1,250,'2026-01-09T11:10:00Z','2026-01-09','UTC'),
                   ('t1','user','tea',1,250,'2026-01-09T13:30:00Z','2026-01-09','UTC'),
                   ('a1','user','apple',1,150,'2026-01-08T18:00:00Z','2026-01-08','UTC'),
                   ('c1','user','cake',1,90,'2026-01-05T18:00:00Z','2026-01-05','UTC'),
                   ('s1','user','soup',1,300,'2026-01-02T12:00:00Z','2026-01-02','UTC'),
                   ('g1','user','gone',1,10,'2026-01-09T12:00:00Z','2026-01-09','UTC'),
                   ('d1','user','cake',1,90,'2026-01-09T12:00:00Z','2026-01-09','UTC'),
                   ('x1','other','apple',1,90,'2026-01-09T12:00:00Z','2026-01-09','UTC'),
                   ('p1','user','private',1,90,'2026-01-09T12:00:00Z','2026-01-09','UTC');",
        )
        .unwrap();
        delete_entry(&conn, "user", "d1").unwrap();
        let now = "2026-01-10T12:00:00Z".parse().unwrap();
        let recent = |limit| {
            recent_foods(&conn, "user", now, 12 * 60, limit)
                .unwrap()
                .into_iter()
                .map(|recent| (recent.food.id, recent.near_time))
                .collect::<Vec<_>>()
        };
        let expected = [
            ("oats", true),   // three times near noon this week
            ("milk", true),   // once, 50 minutes away
            ("tea", false),   // 90 minutes away, but yesterday
            ("apple", false), // two days ago
        ];
        assert_eq!(
            recent(10),
            expected.map(|(id, near)| (id.to_string(), near))
        );
        assert_eq!(recent(1), vec![("oats".to_string(), true)]);
        // Midnight wraps: 23:30 local is near 00:10.
        conn.execute_batch(
            "INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
             VALUES ('late','user','cake',1,90,'2026-01-06T04:30:00Z','2026-01-05','America/Toronto');",
        )
        .unwrap();
        let late = recent_foods(&conn, "user", now, 10, 10).unwrap();
        assert_eq!(late[0].food.id, "cake");
        assert!(late[0].near_time);
    }

    #[test]
    fn meal_defaults_keep_the_latest_matching_amount_and_measure() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Milk');
            INSERT INTO portions(id,food_id,name,grams) VALUES ('cup','food','1 cup',250);
            INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('old','user','food','cup',1,250,'2026-01-01T13:00:00Z','2026-01-01','America/Toronto'),
                   ('breakfast','user','food','cup',0.5,125,'2026-01-02T13:00:00Z','2026-01-02','America/Toronto'),
                   ('snack','user','food',NULL,80,80,'2026-01-02T23:00:00Z','2026-01-02','America/Toronto'),
                   ('other','other','food','cup',9,2250,'2026-01-03T13:00:00Z','2026-01-03','America/Toronto');").unwrap();
        let usage = |minute| {
            last_used(
                &conn,
                &UsageQuery {
                    minute: Some(minute),
                    ..UsageQuery::latest("user", "food")
                },
            )
            .unwrap()
            .unwrap()
        };
        let breakfast = usage(8 * 60);
        assert_eq!(
            (breakfast.portion_id.as_str(), breakfast.quantity),
            ("cup", 0.5)
        );
        let snack = usage(18 * 60);
        assert_eq!(
            (snack.portion_id.as_str(), snack.quantity),
            (GRAMS_1_ID, 80.0)
        );
        assert_eq!(usage(13 * 60).quantity, 80.0); // no nearby use: latest fallback
        delete_entry(&conn, "user", "breakfast").unwrap();
        assert_eq!(usage(8 * 60).quantity, 1.0);
        conn.execute("UPDATE portions SET deleted_at='now' WHERE id='cup'", [])
            .unwrap();
        assert_eq!(
            foods::default_portion_for_usage(&conn, "food", Some("cup"))
                .unwrap()
                .unwrap()
                .id,
            GRAMS_1_ID
        );
        assert!(
            last_used(
                &conn,
                &UsageQuery {
                    minute: Some(480),
                    ..UsageQuery::latest("missing", "food")
                }
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn last_usage_keeps_the_latest_measure_and_quantity() {
        let mut conn = open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
            INSERT INTO portions(id,food_id,name,grams) VALUES ('slice','food','1 slice',30);",
        )
        .unwrap();
        let add = |conn: &mut Connection, user, portion, quantity, time| {
            add_entry(
                conn,
                &NewEntry {
                    user_id: user,
                    food_id: "food",
                    portion_id: portion,
                    quantity,
                    eaten_at: time,
                    local_date: "2026-01-02",
                    time_zone: "UTC",
                },
            )
            .unwrap()
        };
        let slice = add(&mut conn, "user", "slice", 2.5, "2026-01-02T10:00:00Z");
        let usage = last_used(&conn, &UsageQuery::latest("user", "food"))
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                usage.portion_id.as_str(),
                usage.portion_name.as_str(),
                usage.quantity,
                usage.grams
            ),
            ("slice", "1 slice", 2.5, 75.0)
        );
        // Offset timestamps must be compared as instants, not strings.
        let grams = add(
            &mut conn,
            "user",
            GRAMS_1_ID,
            175.0,
            "2026-01-02T09:30:00-02:00",
        );
        add(&mut conn, "other", OUNCES_1_ID, 7.0, "2026-01-02T15:00:00Z");
        let usage = last_used(&conn, &UsageQuery::latest("user", "food"))
            .unwrap()
            .unwrap();
        assert_eq!(
            (usage.portion_id.as_str(), usage.quantity),
            (GRAMS_1_ID, 175.0)
        );
        assert_eq!(
            foods::default_portion(&conn, "user", "food")
                .unwrap()
                .unwrap()
                .id,
            GRAMS_1_ID
        );
        update_amount(&mut conn, "user", &grams, OUNCES_1_ID, 2.25).unwrap();
        let usage = last_used(&conn, &UsageQuery::latest("user", "food"))
            .unwrap()
            .unwrap();
        assert_eq!(
            (usage.portion_id.as_str(), usage.quantity),
            (OUNCES_1_ID, 2.25)
        );
        delete_entry(&conn, "user", &grams).unwrap();
        assert_eq!(
            last_used(&conn, &UsageQuery::latest("user", "food"))
                .unwrap()
                .unwrap()
                .quantity,
            2.5
        );
        delete_entry(&conn, "user", &slice).unwrap();
        assert!(
            last_used(&conn, &UsageQuery::latest("user", "food"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn replacement_preserves_identity_and_time_and_refreshes_nutrients() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('a'),('b')", [])
            .unwrap();
        let make_food = |name: &str, nutrients| {
            foods::insert_food(
                &conn,
                &NewFood {
                    source: FoodSource::Custom,
                    source_id: None,
                    name: name.into(),
                    brand: None,
                    aliases: None,
                    nutrients,
                    portions: vec![],
                    barcodes: vec![],
                },
            )
            .unwrap()
            .unwrap()
        };
        let old = make_food("Old", vec![("energy", 100.0), ("fat", 5.0)]);
        let new = make_food("New", vec![("energy", 200.0), ("protein", 20.0)]);
        let id = add_entry(
            &mut conn,
            &NewEntry {
                user_id: "a",
                food_id: &old,
                portion_id: GRAMS_1_ID,
                quantity: 50.0,
                eaten_at: "2026-01-01T04:30:00Z",
                local_date: "2025-12-31",
                time_zone: "America/Toronto",
            },
        )
        .unwrap();
        assert!(!replace_food(&mut conn, "b", &id, &new, GRAMS_1_ID, 25.0).unwrap());
        assert!(replace_food(&mut conn, "a", &id, &new, "missing", 25.0).is_err());
        assert_eq!(
            entries_for_day(&conn, "a", "2025-12-31").unwrap()[0].food_id,
            old
        );
        assert!(replace_food(&mut conn, "a", &id, &new, GRAMS_1_ID, 25.0).unwrap());
        let entry = entries_for_day(&conn, "a", "2025-12-31").unwrap().remove(0);
        assert_eq!(entry.id, id);
        assert_eq!(entry.food_name, "New");
        assert_eq!(entry.eaten_at, "2026-01-01T04:30:00Z");
        assert_eq!(entry.time_zone, "America/Toronto");
        assert_eq!(entry.grams, 25.0);
        assert_eq!(
            entry
                .nutrients
                .iter()
                .find(|n| n.key == "energy")
                .unwrap()
                .amount,
            50.0
        );
        assert!(!entry.nutrients.iter().any(|n| n.key == "fat"));
        assert!(
            last_used(&conn, &UsageQuery::latest("a", &old))
                .unwrap()
                .is_none()
        );
        assert!(
            last_used(&conn, &UsageQuery::latest("b", &new))
                .unwrap()
                .is_none()
        );
        assert_eq!(
            last_used(&conn, &UsageQuery::latest("a", &new))
                .unwrap()
                .unwrap()
                .local_date,
            "2025-12-31"
        );
        delete_entry(&conn, "a", &id).unwrap();
        assert!(
            last_used(&conn, &UsageQuery::latest("a", &new))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn transfer_is_atomic_and_copies_historical_nutrients() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('a'), ('b')", [])
            .unwrap();
        let food = foods::insert_food(
            &conn,
            &NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Apple".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let id = add_entry(
            &mut conn,
            &NewEntry {
                user_id: "a",
                food_id: &food,
                portion_id: GRAMS_1_ID,
                quantity: 50.0,
                eaten_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
            },
        )
        .unwrap();
        foods::set_nutrient(&conn, &food, "energy", 200.0).unwrap();
        let destination = "2026-01-02T14:00:00Z";
        assert!(
            !transfer_entries(
                &mut conn,
                &TransferInput {
                    user_id: "b",
                    ids: &[id.clone()],
                    times: TransferTimes::Uniform(destination),
                    local_date: "2026-01-02",
                    time_zone: "UTC",
                    action: TransferAction::Copy
                }
            )
            .unwrap()
        );
        assert!(
            !transfer_entries(
                &mut conn,
                &TransferInput {
                    user_id: "a",
                    ids: &[id.clone(), "missing".into()],
                    times: TransferTimes::Uniform(destination),
                    local_date: "2026-01-02",
                    time_zone: "UTC",
                    action: TransferAction::Move
                }
            )
            .unwrap()
        );
        assert_eq!(entries_for_day(&conn, "a", "2026-01-01").unwrap().len(), 1);
        assert!(
            transfer_entries(
                &mut conn,
                &TransferInput {
                    user_id: "a",
                    ids: &[id.clone()],
                    times: TransferTimes::Uniform(destination),
                    local_date: "2026-01-02",
                    time_zone: "UTC",
                    action: TransferAction::Copy
                }
            )
            .unwrap()
        );
        let copied = entries_for_day(&conn, "a", "2026-01-02").unwrap();
        assert_ne!(copied[0].id, id);
        assert_eq!(copied[0].nutrients[0].amount, 50.0);
        let ids = vec![id.clone(), copied[0].id.clone()];
        let times = vec!["2026-01-03T12:00:00Z".into(), "2026-01-03T14:00:42Z".into()];
        assert!(
            !transfer_entries(
                &mut conn,
                &TransferInput {
                    user_id: "a",
                    ids: &[id.clone(), "missing".into()],
                    times: TransferTimes::PerEntry(&times),
                    local_date: "2026-01-03",
                    time_zone: "UTC",
                    action: TransferAction::Copy
                }
            )
            .unwrap()
        );
        assert!(
            entries_for_day(&conn, "a", "2026-01-03")
                .unwrap()
                .is_empty()
        );
        assert!(
            transfer_entries(
                &mut conn,
                &TransferInput {
                    user_id: "a",
                    ids: &ids,
                    times: TransferTimes::PerEntry(&times),
                    local_date: "2026-01-03",
                    time_zone: "UTC",
                    action: TransferAction::Copy
                }
            )
            .unwrap()
        );
        let copies = entries_for_day(&conn, "a", "2026-01-03").unwrap();
        assert_eq!(
            copies
                .iter()
                .map(|entry| entry.eaten_at.clone())
                .collect::<Vec<_>>(),
            times
        );
        assert!(copies.iter().all(|entry| entry.nutrients[0].amount == 50.0));
        assert!(
            transfer_entries(
                &mut conn,
                &TransferInput {
                    user_id: "a",
                    ids: &[id],
                    times: TransferTimes::Uniform(destination),
                    local_date: "2026-01-02",
                    time_zone: "UTC",
                    action: TransferAction::Move
                }
            )
            .unwrap()
        );
        assert!(
            entries_for_day(&conn, "a", "2026-01-01")
                .unwrap()
                .is_empty()
        );
        assert_eq!(entries_for_day(&conn, "a", "2026-01-02").unwrap().len(), 2);
    }

    #[test]
    fn logs_snapshot_and_respects_ownership() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('a'), ('b')", [])
            .unwrap();
        let food = foods::insert_food(
            &conn,
            &NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Banana".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0)],
                portions: vec![NewPortion {
                    name: "1 medium".into(),
                    grams: 120.0,
                    is_label_serving: false,
                }],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let portion = foods::portions(&conn, &food).unwrap().remove(0).id;
        let entry = NewEntry {
            user_id: "a",
            food_id: &food,
            portion_id: &portion,
            quantity: 1.5,
            eaten_at: "2026-01-01T04:30:00Z",
            local_date: "2025-12-31",
            time_zone: "America/Toronto",
        };
        let id = add_entry(&mut conn, &entry).unwrap();
        let stored = entries_for_day(&conn, "a", "2025-12-31").unwrap();
        assert_eq!(stored[0].grams, 180.0);
        assert_eq!(stored[0].food_name, "Banana");
        assert_eq!(stored[0].portion_name, "1 medium");
        assert_eq!(stored[0].quantity, 1.5);
        assert_eq!(stored[0].time_zone, "America/Toronto");
        assert_eq!(
            stored[0].nutrients,
            [EntryNutrient {
                key: "energy".into(),
                amount: 180.0
            }]
        );
        foods::set_nutrient(&conn, &food, "energy", 200.0).unwrap();
        let kcal: f64 = conn
            .query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id = ?1 AND nutrient_key = 'energy'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kcal, 180.0);
        assert!(!update_amount(&mut conn, "b", &id, &portion, 2.0).unwrap());
        assert!(update_amount(&mut conn, "a", &id, &portion, 2.0).unwrap());
        let kcal: f64 = conn
            .query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id = ?1 AND nutrient_key = 'energy'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            kcal, 240.0,
            "scales the original 100 kcal per 100 g snapshot"
        );
        assert!(!delete_entry(&conn, "b", &id).unwrap());
        assert!(update_amount(&mut conn, "a", &id, GRAMS_100_ID, 1.0).unwrap());
        let stored = entries_for_day(&conn, "a", "2025-12-31").unwrap();
        assert_eq!(stored[0].grams, 100.0);
        assert_eq!(stored[0].portion_id, GRAMS_100_ID);
        assert_eq!(stored[0].nutrients[0].amount, 100.0);
        assert!(update_amount(&mut conn, "a", &id, GRAMS_1_ID, 42.0).unwrap());
        let stored = entries_for_day(&conn, "a", "2025-12-31").unwrap();
        assert_eq!(stored[0].grams, 42.0);
        assert_eq!(stored[0].portion_id, GRAMS_1_ID);
        assert_eq!(stored[0].portion_name, "1 g");
        assert_eq!(stored[0].nutrients[0].amount, 42.0);
        assert!(update_amount(&mut conn, "a", &id, OUNCES_1_ID, 2.0).unwrap());
        let stored = entries_for_day(&conn, "a", "2025-12-31").unwrap();
        assert_eq!(stored[0].portion_id, OUNCES_1_ID);
        assert_eq!(stored[0].portion_name, "1 oz");
        assert!((stored[0].grams - 56.699_046_25).abs() < 1e-9);
        assert!((stored[0].nutrients[0].amount - 56.699_046_25).abs() < 1e-9);
        assert!(delete_entry(&conn, "a", &id).unwrap());
        assert!(
            entries_for_day(&conn, "a", "2025-12-31")
                .unwrap()
                .is_empty()
        );
    }
}
