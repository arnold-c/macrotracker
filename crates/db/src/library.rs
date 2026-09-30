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

pub fn imports(conn: &Connection, user: &str) -> Result<Vec<ImportItem>> {
    conn.prepare_cached("SELECT id,food_id,category,name,payload,state,error FROM library_imports WHERE user_id=?1 AND state NOT IN ('ready','dismissed') ORDER BY category,name")?
        .query_map([user], import_row)?.collect()
}

fn import_row(r: &rusqlite::Row<'_>) -> Result<ImportItem> {
    Ok(ImportItem { id:r.get(0)?, food_id:r.get(1)?, category:r.get(2)?, name:r.get(3)?, payload:r.get(4)?, state:r.get(5)?, error:r.get(6)? })
}

/// One worker claims a row in a short write transaction; AI never holds a lock.
pub fn claim(conn: &mut Connection, user: &str) -> Result<Option<ImportItem>> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let item = tx.query_row("SELECT id,food_id,category,name,payload,state,error FROM library_imports WHERE user_id=?1 AND state='pending' ORDER BY updated_at LIMIT 1", [user], import_row).optional()?;
    if let Some(item) = &item {
        tx.execute("UPDATE library_imports SET state='running',error='' WHERE id=?1", [&item.id])?;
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
        tx.execute("UPDATE library_imports SET state='dismissed' WHERE food_id=?1 AND user_id=?2", params![id,user])?;
        tx.execute("DELETE FROM favorite_foods WHERE food_id=?1 AND user_id=?2", params![id,user])?;
    }
    tx.commit()?;
    Ok(changed > 0)
}

pub fn reviewed(conn: &Connection, user: &str, food: &str) -> Result<()> {
    conn.execute("UPDATE library_imports SET state='ready',error='',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE food_id=?1 AND user_id=?2 AND state <> 'dismissed'", params![food,user])?;
    Ok(())
}
