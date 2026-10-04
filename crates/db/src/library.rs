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
    use super::{
        claim_any, custom_reference, dismiss_staged, dismiss_superseded, enqueue_retry, foods,
        resume_interrupted, serving_summary,
    };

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
