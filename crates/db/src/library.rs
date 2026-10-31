//! User-owned library and durable workbook reconstruction queue.
use crate::foods::FoodSummary;
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct ImportItem {
    pub id: String,
    pub food_id: Option<String>,
    pub category: String,
    pub name: String,
    pub payload: String,
    pub state: String,
    pub error: String,
}

pub fn foods(conn: &Connection, user: &str) -> Result<Vec<FoodSummary>> {
    conn.prepare_cached("SELECT id,name,brand,source FROM foods WHERE user_id=?1 AND source IN ('custom','recipe','import') AND library_hidden=0 AND deleted_at IS NULL ORDER BY name")?
        .query_map([user], |r| Ok(FoodSummary { id:r.get(0)?, name:r.get(1)?, brand:r.get(2)?, source:r.get(3)? }))?.collect()
}

/// Promote a visible, owned diary import in place. Keep its import identity,
/// portions, dependencies and historical snapshots; this only changes source.
pub fn convert_to_custom(conn: &Connection, user: &str, id: &str) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE foods SET source='custom',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE id=?1 AND user_id=?2 AND source='import' AND library_hidden=0 AND deleted_at IS NULL",
        params![id, user],
    )? > 0)
}

#[derive(Clone, Default, Serialize)]
pub struct UsageSummary {
    pub usage_count: u64,
    pub last_used_date: Option<String>,
}

/// Owned, visible Library definitions.
const LIBRARY_SCOPE: &str =
    "f.user_id=?1 AND f.source IN ('custom','recipe','import') AND f.library_hidden=0";

/// Live foods in `scope` that this owner has logged, by name. Diary use, not
/// recipe membership: the latest entry supplies its recorded local date;
/// deleted entries and other owners never contribute.
fn used_foods(
    conn: &Connection,
    user: &str,
    scope: &str,
) -> Result<Vec<(FoodSummary, UsageSummary)>> {
    conn.prepare_cached(&format!(
        "WITH usage AS (
            SELECT e.food_id,e.local_date,
                count(*) OVER (PARTITION BY e.food_id) AS uses,
                row_number() OVER (PARTITION BY e.food_id ORDER BY e.eaten_at DESC,e.id DESC) AS latest
            FROM log_entries e JOIN foods f ON f.id=e.food_id
            WHERE e.user_id=?1 AND e.deleted_at IS NULL AND f.deleted_at IS NULL AND {scope}
        ) SELECT f.id,f.name,f.brand,f.source,u.uses,u.local_date
        FROM usage u JOIN foods f ON f.id=u.food_id WHERE u.latest=1 ORDER BY f.name,f.id"
    ))?
    .query_map([user], |row| {
        Ok((
            FoodSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                brand: row.get(2)?,
                source: row.get(3)?,
            },
            UsageSummary {
                usage_count: row.get(4)?,
                last_used_date: row.get(5)?,
            },
        ))
    })?
    .collect()
}

pub fn usage_summaries(
    conn: &Connection,
    user: &str,
) -> Result<std::collections::HashMap<String, UsageSummary>> {
    Ok(used_foods(conn, user, LIBRARY_SCOPE)?
        .into_iter()
        .map(|(food, usage)| (food.id, usage))
        .collect())
}

/// Shared reference-catalogue foods (CNF, USDA, Open Food Facts) this owner
/// has logged; recipes, custom and diary-imported foods are owned instead.
pub fn database_foods(conn: &Connection, user: &str) -> Result<Vec<(FoodSummary, UsageSummary)>> {
    used_foods(conn, user, "f.user_id IS NULL")
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BulkAction {
    Convert,
    Delete,
    Hide,
    Restore,
}

/// All-or-nothing changes: stale/inaccessible selections must not partially
/// change the remaining foods. Reuse the single-food history-preserving actions.
pub fn bulk_action(
    conn: &mut Connection,
    user: &str,
    ids: &[String],
    action: BulkAction,
) -> Result<bool> {
    if ids.is_empty() {
        return Err(rusqlite::Error::InvalidParameterName(
            "Select at least one food".into(),
        ));
    }
    let tx = conn.transaction()?;
    let ids: std::collections::BTreeSet<_> = ids.iter().collect();
    for id in ids {
        let available: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM foods WHERE id=?1 AND user_id=?2
                AND source IN ('custom','recipe','import') AND library_hidden=0 AND deleted_at IS NULL)",
            params![id, user], |row| row.get(0),
        )?;
        if !available {
            return Ok(false);
        }
        let changed = match action {
            BulkAction::Convert => convert_to_custom(&tx, user, id)?,
            BulkAction::Delete => delete_in_transaction(&tx, user, id)?,
            BulkAction::Hide => crate::foods::hide_search_food(&tx, user, id)?,
            BulkAction::Restore => crate::foods::restore_search_food(&tx, user, id)?,
        };
        if !changed {
            return Ok(false);
        }
    }
    tx.commit()?;
    Ok(true)
}

#[derive(Serialize)]
pub struct ServingSummary {
    pub label: String,
    pub grams: f64,
    pub nutrients: std::collections::BTreeMap<String, f64>,
}

/// Library overviews use recipe yield or the primary labelled serving,
/// independent of the user's last diary quantity/measure.
pub fn serving_summary(conn: &Connection, food: &FoodSummary) -> Result<ServingSummary> {
    let recipe_grams = conn
        .query_row(
            "SELECT cooked_grams/servings FROM recipes WHERE food_id=?1 AND deleted_at IS NULL",
            [&food.id],
            |row| row.get::<_, f64>(0),
        )
        .optional()?;
    let (label, grams) = if let Some(grams) = recipe_grams {
        ("Per serving".into(), grams)
    } else {
        let portions = crate::foods::portions(conn, &food.id)?;
        match portions
            .iter()
            .find(|portion| portion.is_label_serving)
            .or_else(|| portions.first())
        {
            Some(portion) => (format!("Per {}", portion.name), portion.grams),
            None => ("Per 100 g (no named serving)".into(), 100.0),
        }
    };
    let nutrients = crate::foods::nutrients(conn, &food.id)?
        .into_iter()
        .filter(|(key, _)| matches!(key.as_str(), "energy" | "protein" | "carbohydrate" | "fat"))
        .map(|(key, amount)| (key, amount * grams / 100.0))
        .collect();
    Ok(ServingSummary {
        label,
        grams,
        nutrients,
    })
}

pub fn imports(conn: &Connection, user: &str) -> Result<Vec<ImportItem>> {
    conn.prepare_cached("SELECT id,food_id,category,name,payload,state,error FROM library_imports WHERE user_id=?1 AND state NOT IN ('ready','dismissed') ORDER BY category,name")?
        .query_map([user], import_row)?.collect()
}

fn import_row(r: &rusqlite::Row<'_>) -> Result<ImportItem> {
    Ok(ImportItem {
        id: r.get(0)?,
        food_id: r.get(1)?,
        category: r.get(2)?,
        name: r.get(3)?,
        payload: r.get(4)?,
        state: r.get(5)?,
        error: r.get(6)?,
    })
}

/// One worker claims a row in a short write transaction; AI never holds a lock.
pub fn claim(conn: &mut Connection, user: &str) -> Result<Option<ImportItem>> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let item = tx.query_row("SELECT id,food_id,category,name,payload,state,error FROM library_imports WHERE user_id=?1 AND state='pending' ORDER BY updated_at LIMIT 1", [user], import_row).optional()?;
    if let Some(item) = &item {
        tx.execute(
            "UPDATE library_imports SET state='running',error='' WHERE id=?1",
            [&item.id],
        )?;
    }
    tx.commit()?;
    Ok(item)
}

/// Claim globally, but return the actual owner with the job. Disabled accounts
/// do not run new AI work. One transaction keeps claims exclusive across users.
pub fn claim_any(conn: &mut Connection) -> Result<Option<(String, ImportItem)>> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let item = tx
        .query_row(
            "SELECT i.id,i.food_id,i.category,i.name,i.payload,i.state,i.error,i.user_id
        FROM library_imports i JOIN auth_accounts a ON a.user_id=i.user_id
        WHERE i.state='pending' AND a.disabled=0 ORDER BY i.updated_at,i.id LIMIT 1",
            [],
            |r| Ok((r.get::<_, String>(7)?, import_row(r)?)),
        )
        .optional()?;
    if let Some((owner, item)) = &item {
        tx.execute(
            "UPDATE library_imports SET state='running',error='' WHERE id=?1 AND user_id=?2",
            params![item.id, owner],
        )?;
    }
    tx.commit()?;
    Ok(item)
}

/// Restart recovery retains the existing global running-to-pending transition.
pub fn resume_interrupted(conn: &Connection) -> Result<()> {
    conn.execute(
        "UPDATE library_imports SET state='pending' WHERE state='running'",
        [],
    )?;
    Ok(())
}

pub fn enqueue_retry(conn: &Connection, user: &str, id: &str) -> Result<()> {
    conn.execute("UPDATE library_imports SET state='pending',error='',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2",params![id,user])?;
    Ok(())
}

/// Rename supersession keeps the historical no-timestamp-update policy.
pub fn dismiss_superseded(conn: &Connection, user: &str, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE library_imports SET state='dismissed' WHERE id=?1 AND user_id=?2",
        params![id, user],
    )?;
    Ok(())
}

pub fn dismiss_staged(conn: &Connection, user: &str, id: &str) -> Result<bool> {
    Ok(conn.execute("UPDATE library_imports SET state='dismissed',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2 AND food_id IS NULL",params![id,user])? > 0)
}

pub fn custom_reference(conn: &Connection, user: &str, food: &str) -> Result<Option<String>> {
    conn.query_row(
        "SELECT payload FROM library_imports WHERE food_id=?1 AND user_id=?2 AND category='custom'",
        params![food, user],
        |row| row.get(0),
    )
    .optional()
}

/// Job identity is checked after AI returns, inside the caller's transaction.
pub fn is_running(conn: &Connection, user: &str, id: &str) -> Result<bool> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM library_imports WHERE id=?1 AND user_id=?2 AND state='running')",
        params![id,user], |row|row.get(0))
}

pub fn running_food(conn: &Connection, user: &str, id: &str) -> Result<Option<String>> {
    conn.query_row("SELECT i.food_id FROM library_imports i JOIN foods f ON f.id=i.food_id WHERE i.id=?1 AND i.user_id=?2 AND i.state='running' AND f.deleted_at IS NULL",
        params![id,user], |row|row.get(0)).optional()
}

/// Release a claimed staged row for the importer's normal collision checks.
/// The caller commits this release before invoking the importer, as before.
pub fn release_for_save(conn: &Connection, user: &str, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE library_imports SET state='needs_review' WHERE id=?1 AND user_id=?2",
        params![id, user],
    )?;
    Ok(())
}

pub fn staged_food(conn: &Connection, user: &str, id: &str) -> Result<Option<String>> {
    conn.query_row(
        "SELECT food_id FROM library_imports WHERE id=?1 AND user_id=?2",
        params![id, user],
        |row| row.get(0),
    )
}

fn insert_reconstructed_ingredients(
    conn: &Connection,
    recipe: &str,
    ingredients: &[(String, f64)],
) -> Result<()> {
    for (position, (id, grams)) in ingredients.iter().enumerate() {
        conn.execute("INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES (?1,?2,?3,?4,?5)",
            params![uuid::Uuid::now_v7().to_string(),recipe,id,grams,position])?;
    }
    Ok(())
}

/// Newly saved workbook recipes use food identity as recipe identity. Replace
/// their temporary snapshot children physically, retaining the existing policy.
/// These functions use, but never commit, the caller's transaction.
pub fn finish_staged_reconstruction(
    conn: &Connection,
    user: &str,
    id: &str,
    food: &str,
    ingredients: &[(String, f64)],
) -> Result<()> {
    // Scope the new DB API without changing the staged branch's existing
    // late-result state/deletion policy or transaction boundaries.
    conn.query_row(
        "SELECT id FROM recipes WHERE food_id=?1 AND user_id=?2",
        params![food, user],
        |row| row.get::<_, String>(0),
    )?;
    conn.execute("DELETE FROM recipe_ingredients WHERE recipe_id=?1", [food])?;
    insert_reconstructed_ingredients(conn, food, ingredients)?;
    conn.execute("UPDATE library_imports SET state='needs_review',error='Ingredients imported with AI. Yield uses the total ingredient mass; review matches and amounts.' WHERE id=?1 AND user_id=?2",params![id,user])?;
    Ok(())
}

/// Existing recipe children are tombstoned. Nutrition and diary snapshots are
/// intentionally not touched; successful reconstruction still needs review.
pub fn finish_existing_reconstruction(
    conn: &Connection,
    user: &str,
    id: &str,
    food: &str,
    ingredients: &[(String, f64)],
) -> Result<()> {
    let recipe: String = conn.query_row(
        "SELECT id FROM recipes WHERE food_id=?1 AND user_id=?2 AND deleted_at IS NULL",
        params![food, user],
        |row| row.get(0),
    )?;
    conn.execute("UPDATE recipe_ingredients SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE recipe_id=?1 AND deleted_at IS NULL",[&recipe])?;
    insert_reconstructed_ingredients(conn, &recipe, ingredients)?;
    conn.execute("UPDATE library_imports SET state='needs_review',error='Ingredients reconstructed automatically. Review matches and amounts, including ordinary catalogue ranking where no classifier choice was available. Exported nutrition remains authoritative.',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2",params![id,user])?;
    Ok(())
}

pub fn fail(conn: &Connection, user: &str, id: &str, error: &str) -> Result<()> {
    conn.execute("UPDATE library_imports SET state='needs_review',error=?3,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2 AND state='running'", params![id,user,error])?;
    Ok(())
}

pub fn delete(conn: &mut Connection, user: &str, id: &str) -> Result<bool> {
    let tx = conn.transaction()?;
    let changed = delete_in_transaction(&tx, user, id)?;
    tx.commit()?;
    Ok(changed)
}

fn delete_in_transaction(conn: &Connection, user: &str, id: &str) -> Result<bool> {
    let changed = conn.execute("UPDATE foods SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2 AND source IN ('custom','recipe','import') AND library_hidden=0 AND deleted_at IS NULL", params![id,user])?;
    if changed > 0 {
        conn.execute("UPDATE recipes SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE food_id=?1 AND user_id=?2", params![id,user])?;
        conn.execute(
            "UPDATE library_imports SET state='dismissed' WHERE food_id=?1 AND user_id=?2",
            params![id, user],
        )?;
        conn.execute(
            "DELETE FROM favorite_foods WHERE food_id=?1 AND user_id=?2",
            params![id, user],
        )?;
    }
    Ok(changed > 0)
}

#[cfg(test)]
mod tests {
    use super::{
        claim_any, custom_reference, dismiss_staged, dismiss_superseded, enqueue_retry, foods,
        resume_interrupted, serving_summary,
    };

    #[test]
    fn usage_counts_only_live_owned_diary_entries_and_uses_the_latest_recorded_date() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO foods(id,user_id,source,name) VALUES ('food','owner','import','Bread'),('unused','owner','custom','Unused'),('foreign','other','custom','Foreign');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone,deleted_at) VALUES
                ('first','owner','food',1,100,'2026-01-03T15:00:00Z','2026-01-04','Pacific/Kiritimati',NULL),
                ('latest','owner','food',1,100,'2026-01-03T20:00:00Z','2026-01-03','America/Toronto',NULL),
                ('older-inserted-last','owner','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC',NULL),
                ('deleted','owner','food',1,100,'2026-02-01T12:00:00Z','2026-02-01','UTC','gone'),
                ('other-use','other','food',1,100,'2026-03-01T12:00:00Z','2026-03-01','UTC',NULL),
                ('foreign-use','other','foreign',1,100,'2026-03-01T12:00:00Z','2026-03-01','UTC',NULL);").unwrap();
        let usage = super::usage_summaries(&conn, "owner").unwrap();
        assert_eq!(usage.len(), 1);
        assert_eq!(usage["food"].usage_count, 3);
        assert_eq!(usage["food"].last_used_date.as_deref(), Some("2026-01-03"));
        assert!(!usage.contains_key("unused"));
        assert!(super::convert_to_custom(&conn, "owner", "food").unwrap());
        assert_eq!(
            super::usage_summaries(&conn, "owner").unwrap()["food"].usage_count,
            3
        );
    }

    #[test]
    fn database_foods_are_live_logged_catalogue_foods_only() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO foods(id,user_id,source,name,brand,deleted_at) VALUES
                ('cnf',NULL,'cnf','Banana',NULL,NULL),('usda',NULL,'usda','Apple','Farm',NULL),
                ('off',NULL,'off','Cereal','Brand',NULL),('unused',NULL,'cnf','Unused',NULL,NULL),
                ('removed',NULL,'cnf','Removed',NULL,'gone'),('other-only',NULL,'cnf','Other',NULL,NULL),
                ('custom','owner','custom','Custom',NULL,NULL),('recipe','owner','recipe','Recipe',NULL,NULL),
                ('import','owner','import','Import',NULL,NULL);
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone,deleted_at) VALUES
                ('b1','owner','cnf',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC',NULL),
                ('b2','owner','cnf',1,100,'2026-01-05T12:00:00Z','2026-01-05','UTC',NULL),
                ('b3','owner','cnf',1,100,'2026-02-01T12:00:00Z','2026-02-01','UTC','gone'),
                ('a','owner','usda',1,100,'2026-01-02T12:00:00Z','2026-01-02','UTC',NULL),
                ('c','owner','off',1,100,'2026-01-03T12:00:00Z','2026-01-03','UTC',NULL),
                ('u','owner','unused',1,100,'2026-01-03T12:00:00Z','2026-01-03','UTC','gone'),
                ('r','owner','removed',1,100,'2026-01-03T12:00:00Z','2026-01-03','UTC',NULL),
                ('o','other','other-only',1,100,'2026-01-03T12:00:00Z','2026-01-03','UTC',NULL),
                ('x1','owner','custom',1,100,'2026-01-03T12:00:00Z','2026-01-03','UTC',NULL),
                ('x2','owner','recipe',1,100,'2026-01-03T12:00:00Z','2026-01-03','UTC',NULL),
                ('x3','owner','import',1,100,'2026-01-03T12:00:00Z','2026-01-03','UTC',NULL);").unwrap();
        let used: Vec<_> = super::database_foods(&conn, "owner")
            .unwrap()
            .into_iter()
            .map(|(food, usage)| {
                (
                    food.id,
                    food.source,
                    food.brand,
                    usage.usage_count,
                    usage.last_used_date,
                )
            })
            .collect();
        assert_eq!(
            used,
            vec![
                (
                    "usda".into(),
                    "usda".into(),
                    Some("Farm".into()),
                    1,
                    Some("2026-01-02".into())
                ),
                (
                    "cnf".into(),
                    "cnf".into(),
                    None,
                    2,
                    Some("2026-01-05".into())
                ),
                (
                    "off".into(),
                    "off".into(),
                    Some("Brand".into()),
                    1,
                    Some("2026-01-03".into())
                ),
            ]
        );
        assert!(super::database_foods(&conn, "nobody").unwrap().is_empty());
    }

    #[test]
    fn bulk_actions_are_atomic_owned_and_preserve_diary_snapshots() {
        use super::{BulkAction, bulk_action};
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO foods(id,user_id,source,name,library_hidden,deleted_at) VALUES
                ('a','owner','import','Bread',0,NULL),('b','owner','import','Butter',0,NULL),
                ('recipe','owner','recipe','Toast',0,NULL),('z-foreign','other','import','Foreign',0,NULL),
                ('z-hidden','owner','import','Snapshot',1,NULL),('z-deleted','owner','import','Deleted',0,'gone');
            INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('recipe','owner','recipe',100,1);
            INSERT INTO library_imports(id,user_id,food_id,category,name,payload,state) VALUES ('stage','owner','recipe','recipe','Toast','{}','needs_review');
            INSERT INTO favorite_foods(user_id,food_id) VALUES ('owner','a');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone) VALUES ('entry','owner','a',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
            INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',123);").unwrap();
        let ids = |values: &[&str]| {
            values
                .iter()
                .map(|id| (*id).to_string())
                .collect::<Vec<_>>()
        };
        for action in [BulkAction::Convert, BulkAction::Delete, BulkAction::Hide] {
            assert!(bulk_action(&mut conn, "owner", &[], action).is_err());
            for invalid in ["z-foreign", "z-hidden", "z-deleted", "z-missing"] {
                assert!(!bulk_action(&mut conn, "owner", &ids(&["a", invalid]), action).unwrap());
                assert_eq!(foods(&conn, "owner").unwrap().len(), 3);
                assert_eq!(
                    foods(&conn, "owner")
                        .unwrap()
                        .iter()
                        .find(|f| f.id == "a")
                        .unwrap()
                        .source,
                    "import"
                );
                assert!(
                    crate::foods::hidden_search_ids(&conn, "owner")
                        .unwrap()
                        .is_empty()
                );
                assert_eq!(
                    crate::foods::favorite_ids(&conn, "owner").unwrap(),
                    vec!["a"]
                );
            }
        }
        assert!(
            !bulk_action(
                &mut conn,
                "owner",
                &ids(&["a", "recipe"]),
                BulkAction::Convert
            )
            .unwrap()
        );
        assert!(
            bulk_action(
                &mut conn,
                "owner",
                &ids(&["a", "b", "a"]),
                BulkAction::Convert
            )
            .unwrap()
        );
        assert!(
            foods(&conn, "owner")
                .unwrap()
                .iter()
                .all(|f| f.source != "import")
        );
        let all = ids(&["a", "b", "recipe"]);
        assert!(bulk_action(&mut conn, "owner", &all, BulkAction::Hide).unwrap());
        assert!(bulk_action(&mut conn, "owner", &all, BulkAction::Hide).unwrap());
        assert_eq!(
            crate::foods::hidden_search_ids(&conn, "owner").unwrap(),
            all
        );
        assert_eq!(foods(&conn, "owner").unwrap().len(), 3);
        assert!(
            crate::foods::search_groups(
                &conn,
                &crate::foods::SearchQuery::new("owner", "Bread", 10)
            )
            .unwrap()
            .custom
            .is_empty()
        );
        assert_eq!(
            crate::foods::favorite_ids(&conn, "owner").unwrap(),
            vec!["a"]
        );
        assert_eq!(
            super::usage_summaries(&conn, "owner").unwrap()["a"].usage_count,
            1
        );
        assert!(
            !bulk_action(
                &mut conn,
                "owner",
                &ids(&["a", "z-foreign"]),
                BulkAction::Restore
            )
            .unwrap()
        );
        assert_eq!(
            crate::foods::hidden_search_ids(&conn, "owner").unwrap(),
            all
        );
        assert!(bulk_action(&mut conn, "owner", &ids(&["a", "b"]), BulkAction::Restore).unwrap());
        assert_eq!(
            crate::foods::hidden_search_ids(&conn, "owner").unwrap(),
            vec!["recipe"]
        );
        assert_eq!(foods(&conn, "owner").unwrap().len(), 3);
        assert_eq!(
            crate::foods::favorite_ids(&conn, "owner").unwrap(),
            vec!["a"]
        );
        assert_eq!(
            super::usage_summaries(&conn, "owner").unwrap()["a"].usage_count,
            1
        );
        crate::foods::restore_search_foods(&conn, "owner").unwrap();
        assert_eq!(
            crate::foods::search_groups(
                &conn,
                &crate::foods::SearchQuery::new("owner", "Bread", 10)
            )
            .unwrap()
            .custom
            .len(),
            1
        );
        assert!(bulk_action(&mut conn, "owner", &all, BulkAction::Delete).unwrap());
        assert!(foods(&conn, "owner").unwrap().is_empty());
        assert!(
            crate::foods::favorite_ids(&conn, "owner")
                .unwrap()
                .is_empty()
        );
        assert!(super::imports(&conn, "owner").unwrap().is_empty());
        assert!(
            conn.query_row(
                "SELECT deleted_at IS NOT NULL FROM recipes WHERE id='recipe'",
                [],
                |r| r.get::<_, bool>(0)
            )
            .unwrap()
        );
        assert_eq!(
            conn.query_row(
                "SELECT grams FROM log_entries WHERE id='entry' AND deleted_at IS NULL",
                [],
                |r| r.get::<_, f64>(0)
            )
            .unwrap(),
            100.0
        );
        assert_eq!(
            conn.query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id='entry'",
                [],
                |r| r.get::<_, f64>(0)
            )
            .unwrap(),
            123.0
        );
    }

    #[test]
    fn conversion_moves_imports_in_place_without_changing_history_or_dependencies() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO foods(id,user_id,source,source_id,name,brand,aliases,updated_at) VALUES
                ('food','owner','import','owner:bread','Bread','Bakery','Loaf','2026-01-01');
            INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('food','energy',250);
            INSERT INTO portions(id,food_id,name,grams,is_label_serving) VALUES ('slice','food','1 slice',40,1);
            INSERT INTO barcodes(food_id,gtin) VALUES ('food','00027000612323');
            INSERT INTO favorite_foods(user_id,food_id) VALUES ('owner','food');
            INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
                VALUES ('entry','owner','food','slice',2,80,'2026-01-01T12:00:00Z','2026-01-01','UTC');
            INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',123);
            INSERT INTO foods(id,user_id,source,name) VALUES ('recipe','owner','recipe','Toast');
            INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('recipe','owner','recipe',40,1);
            INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES ('ingredient','recipe','food',40,0);").unwrap();
        assert!(!super::convert_to_custom(&conn, "other", "food").unwrap());
        assert!(super::convert_to_custom(&conn, "owner", "food").unwrap());
        assert!(!super::convert_to_custom(&conn, "owner", "food").unwrap());
        let saved: (String, String, String, String, String, bool) = conn.query_row(
            "SELECT source,source_id,name,brand,aliases,updated_at <> '2026-01-01' FROM foods WHERE id='food'",
            [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)),
        ).unwrap();
        assert_eq!(
            saved,
            (
                "custom".into(),
                "owner:bread".into(),
                "Bread".into(),
                "Bakery".into(),
                "Loaf".into(),
                true
            )
        );
        assert!(
            foods(&conn, "owner")
                .unwrap()
                .iter()
                .all(|f| f.source != "import")
        );
        assert_eq!(
            crate::custom_foods::list(&conn, "owner").unwrap()[0].id,
            "food"
        );
        assert_eq!(
            crate::foods::nutrients(&conn, "food").unwrap(),
            vec![("energy".into(), 250.0)]
        );
        let portion = crate::foods::portions(&conn, "food").unwrap().remove(0);
        assert_eq!(
            (portion.id.as_str(), portion.grams, portion.is_label_serving),
            ("slice", 40.0, true)
        );
        assert_eq!(
            crate::foods::foods_by_barcode(&conn, "00027000612323").unwrap()[0].id,
            "food"
        );
        for (table, column, id) in [
            ("favorite_foods", "food_id", "food"),
            ("recipe_ingredients", "food_id", "food"),
            ("log_entries", "portion_id", "slice"),
        ] {
            assert_eq!(
                conn.query_row(
                    &format!("SELECT count(*) FROM {table} WHERE {column}=?1"),
                    [id],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                1
            );
        }
        let snapshot: f64 = conn
            .query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id='entry' AND nutrient_key='energy'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(snapshot, 123.0);
        for (sources, count) in [(&["import"][..], 0), (&["custom"][..], 1)] {
            let result = crate::foods::search_groups(
                &conn,
                &crate::foods::SearchQuery {
                    sources,
                    ..crate::foods::SearchQuery::new("owner", "Bread", 10)
                },
            )
            .unwrap();
            assert_eq!(result.custom.len(), count);
        }
    }

    #[test]
    fn conversion_rejects_non_import_deleted_hidden_and_foreign_foods() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO foods(id,user_id,source,name,library_hidden,deleted_at) VALUES
                ('hidden','owner','import','Snapshot',1,NULL),
                ('deleted','owner','import','Deleted',0,'gone'),
                ('foreign','other','import','Foreign',0,NULL),
                ('custom','owner','custom','Custom',0,NULL),
                ('recipe','owner','recipe','Recipe',0,NULL),
                ('reference',NULL,'cnf','Catalogue',0,NULL);",
        )
        .unwrap();
        for id in [
            "hidden",
            "deleted",
            "foreign",
            "custom",
            "recipe",
            "reference",
            "missing",
        ] {
            assert!(
                !super::convert_to_custom(&conn, "owner", id).unwrap(),
                "{id}"
            );
        }
    }

    #[test]
    fn reconstruction_queries_are_owned_and_do_not_commit_callers_transaction() {
        use super::{
            finish_existing_reconstruction, finish_staged_reconstruction, is_running,
            release_for_save, running_food, staged_food,
        };
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO foods(id,user_id,source,name,library_hidden) VALUES
                ('recipe','owner','recipe','Soup',0),('hidden','owner','import','Snapshot',1);
            INSERT INTO foods(id,source,name) VALUES ('ingredient','cnf','Beans');
            INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings,nutrition_basis)
            VALUES ('recipe','owner','recipe',200,2,'exported');
            INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('recipe','energy',400);
            INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position) VALUES ('old','recipe','ingredient',10,0);
            INSERT INTO library_imports(id,user_id,food_id,category,name,payload,state,updated_at)
            VALUES ('job','owner','recipe','recipe','Soup','{}','running','2026-01-01');").unwrap();
        assert!(is_running(&conn, "owner", "job").unwrap());
        assert!(!is_running(&conn, "other", "job").unwrap());
        assert_eq!(
            running_food(&conn, "owner", "job").unwrap(),
            Some("recipe".into())
        );
        assert_eq!(running_food(&conn, "other", "job").unwrap(), None);
        assert!(staged_food(&conn, "other", "job").is_err());
        let ingredients = vec![("ingredient".to_string(), 200.0)];
        assert!(
            finish_existing_reconstruction(&conn, "other", "job", "recipe", &ingredients).is_err()
        );
        assert!(
            finish_staged_reconstruction(&conn, "other", "job", "recipe", &ingredients).is_err()
        );
        {
            let tx = conn.transaction().unwrap();
            release_for_save(&tx, "owner", "job").unwrap();
            assert!(!is_running(&tx, "owner", "job").unwrap());
            assert_eq!(
                staged_food(&tx, "owner", "job").unwrap(),
                Some("recipe".into())
            );
            finish_staged_reconstruction(&tx, "owner", "job", "recipe", &ingredients).unwrap();
        }
        assert!(is_running(&conn, "owner", "job").unwrap());
        let old_live = |conn: &rusqlite::Connection| {
            conn.query_row(
                "SELECT deleted_at IS NULL FROM recipe_ingredients WHERE id='old'",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap()
        };
        assert!(old_live(&conn));
        {
            let tx = conn.transaction().unwrap();
            finish_existing_reconstruction(&tx, "owner", "job", "recipe", &ingredients).unwrap();
            assert!(!old_live(&tx));
        }
        assert!(old_live(&conn));
        finish_existing_reconstruction(&conn, "owner", "job", "recipe", &ingredients).unwrap();
        assert!(!is_running(&conn, "owner", "job").unwrap());
        assert!(!old_live(&conn));
        assert_eq!(
            crate::foods::nutrients(&conn, "recipe").unwrap(),
            vec![("energy".into(), 400.0)]
        );
        assert!(crate::foods::library_ingredient_available(&conn, "owner", "ingredient").unwrap());
        assert!(!crate::foods::library_ingredient_available(&conn, "other", "recipe").unwrap());
        assert!(!crate::foods::library_ingredient_available(&conn, "owner", "hidden").unwrap());
        conn.execute(
            "UPDATE foods SET deleted_at='gone' WHERE id='ingredient'",
            [],
        )
        .unwrap();
        assert!(!crate::foods::library_ingredient_available(&conn, "owner", "ingredient").unwrap());
    }

    #[test]
    fn retry_dismiss_reference_and_restart_preserve_queue_scope() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO foods(id,user_id,source,name) VALUES ('food','owner','custom','Food');
            INSERT INTO library_imports(id,user_id,food_id,category,name,payload,state,error,updated_at) VALUES
            ('staged','owner',NULL,'recipe','Staged','{}','needs_review','review','2026-01-01'),
            ('saved','owner','food','custom','Saved','{\"original\":true}','needs_review','review','2026-01-01'),
            ('running','owner',NULL,'recipe','Running','{}','running','','2026-01-01'),
            ('foreign','other',NULL,'recipe','Foreign','{}','running','','2026-01-01');").unwrap();
        let state = |id| {
            conn.query_row(
                "SELECT state FROM library_imports WHERE id=?1",
                [id],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
        };
        enqueue_retry(&conn, "other", "staged").unwrap();
        assert_eq!(state("staged"), "needs_review");
        assert!(!dismiss_staged(&conn, "other", "staged").unwrap());
        assert!(!dismiss_staged(&conn, "owner", "saved").unwrap());
        assert_eq!(custom_reference(&conn, "other", "food").unwrap(), None);
        assert_eq!(
            custom_reference(&conn, "owner", "food").unwrap(),
            Some("{\"original\":true}".into())
        );
        enqueue_retry(&conn, "owner", "staged").unwrap();
        assert_eq!(state("staged"), "pending");
        assert!(dismiss_staged(&conn, "owner", "staged").unwrap());
        assert!(dismiss_staged(&conn, "owner", "staged").unwrap());
        dismiss_superseded(&conn, "other", "saved").unwrap();
        assert_eq!(state("saved"), "needs_review");
        dismiss_superseded(&conn, "owner", "saved").unwrap();
        assert_eq!(state("saved"), "dismissed");
        let timestamp: String = conn
            .query_row(
                "SELECT updated_at FROM library_imports WHERE id='saved'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(timestamp, "2026-01-01");
        resume_interrupted(&conn).unwrap();
        assert_eq!(state("running"), "pending");
        assert_eq!(state("foreign"), "pending");
        assert_eq!(state("saved"), "dismissed");
    }

    #[test]
    fn global_queue_claims_retain_owners_and_skip_disabled_accounts() {
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('a'),('b'),('disabled');
            INSERT INTO auth_accounts(user_id,username,password_hash,disabled) VALUES ('a','a','hash',0),('b','b','hash',0),('disabled','disabled','hash',1);
            INSERT INTO library_imports(id,user_id,category,name,payload,state,updated_at) VALUES
                ('job-a','a','recipe','A','{}','pending','2026-01-02'),
                ('job-b','b','recipe','B','{}','pending','2026-01-01'),
                ('job-disabled','disabled','recipe','Disabled','{}','pending','2025-01-01');").unwrap();
        let (owner, item) = claim_any(&mut conn).unwrap().unwrap();
        assert_eq!(owner, "b");
        assert_eq!(item.id, "job-b");
        let (owner, item) = claim_any(&mut conn).unwrap().unwrap();
        assert_eq!(owner, "a");
        assert_eq!(item.id, "job-a");
        assert!(claim_any(&mut conn).unwrap().is_none());
        conn.execute(
            "UPDATE auth_accounts SET disabled=0 WHERE user_id='disabled'",
            [],
        )
        .unwrap();
        assert_eq!(claim_any(&mut conn).unwrap().unwrap().0, "disabled");
    }

    #[test]
    fn serving_overviews_use_yield_and_labels_without_inventing_missing_macros() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,user_id,source,name) VALUES
                ('recipe','user','recipe','Tacos'),('custom','user','custom','Bread'),
                ('plain','user','import','No serving'),('other','other','custom','Other food');
            INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings) VALUES ('recipe-row','user','recipe',1200,4);
            INSERT INTO portions(id,food_id,name,grams,is_label_serving,position) VALUES
                ('taco','recipe','1 taco',100,0,0),
                ('slice','custom','1 slice',30,0,0),('label','custom','2 slices',60,1,1);
            INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES
                ('recipe','energy',200),('recipe','protein',10),('recipe','carbohydrate',20),('recipe','fat',5),
                ('custom','energy',250),('custom','protein',8),('plain','energy',100);").unwrap();
        let mine = foods(&conn, "user").unwrap();
        assert_eq!(mine.len(), 3);
        let summary = |id: &str| {
            serving_summary(&conn, mine.iter().find(|food| food.id == id).unwrap()).unwrap()
        };
        let recipe = summary("recipe");
        assert_eq!(recipe.label, "Per serving");
        assert_eq!(recipe.grams, 300.0);
        assert_eq!(recipe.nutrients["energy"], 600.0);
        assert_eq!(recipe.nutrients["protein"], 30.0);
        assert_eq!(recipe.nutrients["carbohydrate"], 60.0);
        assert_eq!(recipe.nutrients["fat"], 15.0);
        let custom = summary("custom");
        assert_eq!(custom.label, "Per 2 slices");
        assert_eq!(custom.grams, 60.0);
        assert_eq!(custom.nutrients["energy"], 150.0);
        assert_eq!(custom.nutrients["protein"], 4.8);
        assert!(!custom.nutrients.contains_key("fat"));
        let plain = summary("plain");
        assert_eq!(plain.label, "Per 100 g (no named serving)");
        assert_eq!(plain.nutrients["energy"], 100.0);
    }
}

pub fn reviewed(conn: &Connection, user: &str, food: &str) -> Result<()> {
    conn.execute("UPDATE library_imports SET state='ready',error='',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE food_id=?1 AND user_id=?2 AND state <> 'dismissed'", params![food,user])?;
    Ok(())
}
