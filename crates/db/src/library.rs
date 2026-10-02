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

pub fn fail(conn: &Connection, user: &str, id: &str, error: &str) -> Result<()> {
    conn.execute("UPDATE library_imports SET state='needs_review',error=?3,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2 AND state='running'", params![id,user,error])?;
    Ok(())
}

pub fn delete(conn: &mut Connection, user: &str, id: &str) -> Result<bool> {
    let tx = conn.transaction()?;
    let changed = tx.execute("UPDATE foods SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2 AND source IN ('custom','recipe','import') AND library_hidden=0 AND deleted_at IS NULL", params![id,user])?;
    if changed > 0 {
        tx.execute("UPDATE recipes SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE food_id=?1 AND user_id=?2", params![id,user])?;
        tx.execute(
            "UPDATE library_imports SET state='dismissed' WHERE food_id=?1 AND user_id=?2",
            params![id, user],
        )?;
        tx.execute(
            "DELETE FROM favorite_foods WHERE food_id=?1 AND user_id=?2",
            params![id, user],
        )?;
    }
    tx.commit()?;
    Ok(changed > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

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
