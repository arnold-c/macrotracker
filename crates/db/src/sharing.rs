//! Atomic, recipient-owned Library copies. No personal usage state is copied.
use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

const MAX_FOODS: usize = 1000;
const MAX_DEPTH: usize = 32;

#[derive(Debug, Serialize)]
pub struct Recipient {
    pub id: String,
    pub username: String,
}

pub fn recipients(conn: &Connection, sender: &str) -> Result<Vec<Recipient>> {
    conn.prepare_cached("SELECT user_id,username FROM auth_accounts WHERE disabled=0 AND user_id<>?1 ORDER BY username COLLATE NOCASE")?
        .query_map([sender], |r| Ok(Recipient { id: r.get(0)?, username: r.get(1)? }))?.collect()
}

/// Hidden entry-only recipe variants are shareable only through their owner's diary.
pub fn eligible(conn: &Connection, sender: &str, id: &str) -> Result<bool> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM foods f WHERE f.id=?1 AND f.user_id=?2
        AND f.deleted_at IS NULL AND f.source IN ('custom','recipe') AND
        (f.library_hidden=0 OR EXISTS(SELECT 1 FROM recipes r JOIN log_entries e ON e.food_id=r.food_id
          WHERE r.food_id=f.id AND r.user_id=?2 AND r.original_recipe_food_id IS NOT NULL
          AND r.deleted_at IS NULL AND e.user_id=?2 AND e.deleted_at IS NULL)))",
        params![id,sender], |r| r.get(0))
}

#[derive(Debug, Serialize)]
pub struct Item {
    pub id: String,
    pub name: String,
}
#[derive(Debug, Serialize)]
pub struct Delivery {
    pub recipient: Recipient,
    pub copied: Vec<Item>,
    /// Includes dependencies reused from an earlier share; never overwrites them.
    pub skipped: Vec<Item>,
}

fn invalid() -> Error {
    Error::InvalidParameterName(
        "Unavailable sharing item or recipient, or recipe graph exceeds sharing limits".into(),
    )
}
fn new_id() -> String {
    Uuid::now_v7().to_string()
}

#[derive(Clone)]
struct Ingredient {
    food_id: String,
    grams: f64,
    position: i64,
    source_text: String,
    source_grams: Option<f64>,
}

struct Node {
    personal: bool,
    height: usize,
    ingredients: Vec<Ingredient>,
    recipe_id: Option<String>,
}

/// Validate the entire graph before writes, even when some copies already exist.
/// Tombstoned dependencies are valid history references, but cannot be roots.
fn visit(
    conn: &Connection,
    sender: &str,
    id: &str,
    depth: usize,
    graph: &mut BTreeMap<String, Node>,
    visiting: &mut BTreeSet<String>,
) -> Result<()> {
    if depth > MAX_DEPTH || visiting.contains(id) {
        return Err(invalid());
    }
    if let Some(node) = graph.get(id) {
        return if depth + node.height <= MAX_DEPTH {
            Ok(())
        } else {
            Err(invalid())
        };
    }
    if graph.len() + visiting.len() >= MAX_FOODS {
        return Err(invalid());
    }
    let (owner, source): (Option<String>, String) =
        conn.query_row("SELECT user_id,source FROM foods WHERE id=?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let personal = owner.as_deref() == Some(sender);
    if !personal && (owner.is_some() || !["usda", "cnf", "off"].contains(&source.as_str())) {
        return Err(invalid());
    }
    visiting.insert(id.to_owned());
    let recipe_id = if source == "recipe" {
        Some(conn.query_row(
            "SELECT id FROM recipes WHERE food_id=?1 AND user_id=?2",
            params![id, sender],
            |r| r.get::<_, String>(0),
        )?)
    } else {
        None
    };
    let ingredients = if let Some(recipe) = &recipe_id {
        conn.prepare_cached("SELECT food_id,grams,position,source_text,source_grams FROM recipe_ingredients WHERE recipe_id=?1 AND deleted_at IS NULL ORDER BY position")?
            .query_map([recipe], |r| Ok(Ingredient { food_id: r.get(0)?, grams: r.get(1)?, position: r.get(2)?, source_text: r.get(3)?, source_grams: r.get(4)? }))?.collect::<Result<Vec<_>>>()?
    } else {
        vec![]
    };
    for ingredient in &ingredients {
        visit(
            conn,
            sender,
            &ingredient.food_id,
            depth + 1,
            graph,
            visiting,
        )?;
    }
    let height = ingredients
        .iter()
        .map(|ingredient| graph[&ingredient.food_id].height + 1)
        .max()
        .unwrap_or(0);
    if depth + height > MAX_DEPTH {
        return Err(invalid());
    }
    visiting.remove(id);
    graph.insert(
        id.to_owned(),
        Node {
            personal,
            height,
            ingredients,
            recipe_id,
        },
    );
    Ok(())
}

struct Copier<'a> {
    conn: &'a Connection,
    recipient: &'a str,
    include_photos: bool,
    graph: &'a BTreeMap<String, Node>,
    mapped: BTreeMap<String, String>,
    copied: Vec<Item>,
    skipped: Vec<Item>,
}
impl Copier<'_> {
    fn copy(&mut self, source: &str) -> Result<String> {
        if let Some(id) = self.mapped.get(source) {
            return Ok(id.clone());
        }
        let node = self.graph.get(source).ok_or_else(invalid)?;
        if !node.personal {
            return Ok(source.to_owned());
        }
        let name: String =
            self.conn
                .query_row("SELECT name FROM foods WHERE id=?1", [source], |r| r.get(0))?;
        let existing: Option<String> = self.conn.query_row("SELECT f.id FROM shared_food_copies s JOIN foods f ON f.id=s.copy_food_id
            WHERE s.recipient_id=?1 AND s.source_food_id=?2 AND f.user_id=?1 AND f.deleted_at IS NULL",
            params![self.recipient,source], |r| r.get(0)).optional()?;
        if let Some(id) = existing {
            self.mapped.insert(source.into(), id.clone());
            self.skipped.push(Item {
                id: id.clone(),
                name,
            });
            return Ok(id);
        }
        let ingredients = node.ingredients.clone();
        let recipe = node.recipe_id.clone();
        let mut mapped_ingredients = vec![];
        for mut ingredient in ingredients {
            ingredient.food_id = self.copy(&ingredient.food_id)?;
            mapped_ingredients.push(ingredient);
        }
        let id = new_id();
        // Deliberately omit source/import identity, history, favourites, barcode
        // preferences and original_recipe_food_id. Variants become editable recipes.
        self.conn.execute("INSERT INTO foods(id,user_id,source,name,brand,aliases,portion_reference,library_hidden)
            SELECT ?1,?2,source,name,brand,aliases,portion_reference,
              CASE WHEN source='recipe' THEN 0 ELSE library_hidden END FROM foods WHERE id=?3",
            params![id,self.recipient,source])?;
        self.conn.execute("INSERT INTO food_nutrients SELECT ?1,nutrient_key,amount_per_100g FROM food_nutrients WHERE food_id=?2", params![id,source])?;
        let portions = self.conn.prepare_cached("SELECT name,grams,is_label_serving,position FROM portions WHERE food_id=?1 AND deleted_at IS NULL ORDER BY position")?
            .query_map([source], |r| Ok((r.get::<_,String>(0)?,r.get::<_,f64>(1)?,r.get::<_,bool>(2)?,r.get::<_,i64>(3)?)))?.collect::<Result<Vec<_>>>()?;
        for (label, grams, serving, position) in portions {
            self.conn.execute("INSERT INTO portions(id,food_id,name,grams,is_label_serving,position) VALUES (?1,?2,?3,?4,?5,?6)", params![new_id(),id,label,grams,serving,position])?;
        }
        self.conn.execute(
            "INSERT INTO barcodes SELECT gtin,?1 FROM barcodes WHERE food_id=?2",
            params![id, source],
        )?;
        if let Some(recipe) = recipe {
            let import_source: Option<String> = self.conn.query_row(
                "SELECT import_source FROM recipes WHERE id=?1",
                [&recipe],
                |r| r.get(0),
            )?;
            let import_source = import_source
                .map(|json| -> Result<Option<String>> {
                    let source: crate::recipes::RecipeSource =
                        serde_json::from_str(&json).map_err(|_| invalid())?;
                    Ok(
                        if !self.include_photos
                            && matches!(source, crate::recipes::RecipeSource::Photo { .. })
                        {
                            None
                        } else {
                            Some(json)
                        },
                    )
                })
                .transpose()?
                .flatten();
            let recipe_id = new_id();
            self.conn.execute("INSERT INTO recipes(id,user_id,food_id,cooked_grams,servings,export_notes,nutrition_basis,item_label,item_count,import_source,reference_url)
                SELECT ?1,?2,?3,cooked_grams,servings,export_notes,nutrition_basis,item_label,item_count,?4,reference_url FROM recipes WHERE id=?5",
                params![recipe_id,self.recipient,id,import_source,recipe])?;
            for ingredient in mapped_ingredients {
                self.conn.execute("INSERT INTO recipe_ingredients(id,recipe_id,food_id,grams,position,source_text,source_grams) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![new_id(),recipe_id,ingredient.food_id,ingredient.grams,ingredient.position,ingredient.source_text,ingredient.source_grams])?;
            }
        }
        self.conn.execute("INSERT INTO shared_food_copies(recipient_id,source_food_id,copy_food_id) VALUES (?1,?2,?3)
            ON CONFLICT(recipient_id,source_food_id) DO UPDATE SET copy_food_id=excluded.copy_food_id", params![self.recipient,source,id])?;
        self.mapped.insert(source.into(), id.clone());
        self.copied.push(Item {
            id: id.clone(),
            name,
        });
        Ok(id)
    }
}

pub fn share(
    conn: &mut Connection,
    sender: &str,
    food_ids: &[String],
    recipient_ids: &[String],
    include_photos: bool,
) -> Result<Vec<Delivery>> {
    if food_ids.is_empty()
        || food_ids.len() > 100
        || recipient_ids.is_empty()
        || recipient_ids.len() > 20
    {
        return Err(invalid());
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let enabled: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM auth_accounts WHERE user_id=?1 AND disabled=0)",
        [sender],
        |r| r.get(0),
    )?;
    if !enabled {
        return Err(invalid());
    }
    let available = recipients(&tx, sender)?;
    let recipients = recipient_ids
        .iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|id| {
            available
                .iter()
                .find(|user| &user.id == id)
                .map(|user| Recipient {
                    id: user.id.clone(),
                    username: user.username.clone(),
                })
                .ok_or_else(invalid)
        })
        .collect::<Result<Vec<_>>>()?;
    let roots: BTreeSet<_> = food_ids.iter().collect();
    let mut graph = BTreeMap::new();
    for id in &roots {
        if !eligible(&tx, sender, id)? {
            return Err(invalid());
        }
        visit(&tx, sender, id, 0, &mut graph, &mut BTreeSet::new())?;
    }
    let mut deliveries = vec![];
    for recipient in recipients {
        let mut copier = Copier {
            conn: &tx,
            recipient: &recipient.id,
            include_photos,
            graph: &graph,
            mapped: BTreeMap::new(),
            copied: vec![],
            skipped: vec![],
        };
        for id in &roots {
            copier.copy(id)?;
        }
        deliveries.push(Delivery {
            copied: copier.copied,
            skipped: copier.skipped,
            recipient,
        });
    }
    tx.commit()?;
    Ok(deliveries)
}

#[cfg(test)]
#[path = "sharing_tests.rs"]
mod tests;
