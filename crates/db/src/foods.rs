//! Foods: insertion, full-text search and detail lookups.

use rusqlite::{Connection, OptionalExtension, Result, params};
use tracker_core::food::FoodSource;
use uuid::Uuid;

/// A virtual portion available for every food without storing millions
/// of redundant 100 g rows in the reference catalogue.
pub const GRAMS_100_ID: &str = "100g";
pub const GRAMS_1_ID: &str = "1g";
pub const OUNCES_1_ID: &str = "1oz";
const GRAMS_PER_OUNCE: f64 = 28.349_523_125;

pub fn virtual_portion(grams: f64, quantity: f64) -> &'static str {
    if (grams - quantity).abs() < 1e-8 {
        GRAMS_1_ID
    } else if (grams - quantity * GRAMS_PER_OUNCE).abs() < 1e-8 {
        OUNCES_1_ID
    } else {
        GRAMS_100_ID
    }
}

pub fn grams_per_portion(conn: &Connection, food_id: &str, portion_id: &str) -> Result<f64> {
    if [GRAMS_100_ID, GRAMS_1_ID, OUNCES_1_ID].contains(&portion_id) {
        let mass = match portion_id {
            GRAMS_1_ID => 1.0,
            OUNCES_1_ID => GRAMS_PER_OUNCE,
            _ => 100.0,
        };
        conn.query_row(
            "SELECT ?2 FROM foods WHERE id=?1 AND deleted_at IS NULL",
            params![food_id, mass],
            |row| row.get(0),
        )
    } else {
        conn.query_row(
            "SELECT p.grams FROM portions p JOIN foods f ON f.id=p.food_id
            WHERE p.id=?1 AND p.food_id=?2 AND p.deleted_at IS NULL AND f.deleted_at IS NULL",
            params![portion_id, food_id],
            |row| row.get(0),
        )
    }
}

/// A food to insert, with its nutrients (per 100 g), portions and barcodes.
#[derive(Debug, Clone, PartialEq)]
pub struct NewFood {
    pub source: FoodSource,
    pub source_id: Option<String>,
    pub name: String,
    pub brand: Option<String>,
    /// Extra search terms (e.g. CNF alternate descriptions).
    pub aliases: Option<String>,
    pub nutrients: Vec<(&'static str, f64)>,
    pub portions: Vec<NewPortion>,
    /// Normalised 14-digit GTINs.
    pub barcodes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewPortion {
    pub name: String,
    pub grams: f64,
    pub is_label_serving: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoodSummary {
    pub id: String,
    pub name: String,
    pub brand: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Portion {
    pub id: String,
    pub name: String,
    pub grams: f64,
    pub is_label_serving: bool,
}

/// Inserts a food unless one with the same source and source id exists.
/// Returns the new food's id, or `None` if it was already present.
pub fn insert_food(conn: &Connection, food: &NewFood) -> Result<Option<String>> {
    if let Some(source_id) = &food.source_id
        && exists(conn, food.source, source_id)?
    {
        return Ok(None);
    }
    let id = Uuid::now_v7().to_string();
    conn.prepare_cached(
        "INSERT INTO foods (id, source, source_id, name, brand, aliases)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![
        id,
        food.source.as_str(),
        food.source_id,
        food.name,
        food.brand,
        food.aliases
    ])?;
    insert_nutrients(conn, &id, &food.nutrients)?;
    insert_portions(conn, &id, &food.portions)?;
    insert_barcodes(conn, &id, &food.barcodes)?;
    Ok(Some(id))
}

fn exists(conn: &Connection, source: FoodSource, source_id: &str) -> Result<bool> {
    conn.prepare_cached("SELECT 1 FROM foods WHERE source = ?1 AND source_id = ?2")?
        .query_row(params![source.as_str(), source_id], |_| Ok(()))
        .optional()
        .map(|found| found.is_some())
}

fn insert_nutrients(conn: &Connection, food_id: &str, nutrients: &[(&str, f64)]) -> Result<()> {
    nutrients
        .iter()
        .try_for_each(|(key, amount)| set_nutrient(conn, food_id, key, *amount))
}

/// Sets a nutrient amount per 100 g, replacing any existing value.
pub fn set_nutrient(conn: &Connection, food_id: &str, key: &str, amount: f64) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO food_nutrients (food_id, nutrient_key, amount_per_100g) VALUES (?1, ?2, ?3)
         ON CONFLICT (food_id, nutrient_key) DO UPDATE SET amount_per_100g = excluded.amount_per_100g",
    )?
    .execute(params![food_id, key, amount])?;
    Ok(())
}

/// Sets a nutrient amount only if the food has no value for it yet
/// (e.g. a fallback energy figure).
pub fn set_nutrient_if_missing(
    conn: &Connection,
    food_id: &str,
    key: &str,
    amount: f64,
) -> Result<()> {
    conn.prepare_cached(
        "INSERT OR IGNORE INTO food_nutrients (food_id, nutrient_key, amount_per_100g) VALUES (?1, ?2, ?3)",
    )?
    .execute(params![food_id, key, amount])?;
    Ok(())
}

/// Sets a food's brand.
pub fn set_brand(conn: &Connection, food_id: &str, brand: &str) -> Result<()> {
    conn.prepare_cached("UPDATE foods SET brand = ?2 WHERE id = ?1")?
        .execute(params![food_id, brand])?;
    Ok(())
}

/// Provenance within FDC: a branded product is not necessarily labelled
/// with a brand or barcode in the downloaded dataset.
pub fn set_catalogue(conn: &Connection, food_id: &str, branded: bool) -> Result<()> {
    conn.prepare_cached("UPDATE foods SET catalogue = ?2 WHERE id = ?1")?
        .execute(params![food_id, if branded { "branded" } else { "common" }])?;
    Ok(())
}

/// Appends portions to a food, after any it already has.
pub fn add_portions(conn: &Connection, food_id: &str, portions: &[NewPortion]) -> Result<()> {
    insert_portions(conn, food_id, portions)
}

/// Attaches normalised GTINs to a food.
pub fn add_barcodes(conn: &Connection, food_id: &str, barcodes: &[String]) -> Result<()> {
    insert_barcodes(conn, food_id, barcodes)
}

fn insert_portions(conn: &Connection, food_id: &str, portions: &[NewPortion]) -> Result<()> {
    let start: usize = conn
        .prepare_cached("SELECT count(*) FROM portions WHERE food_id = ?1")?
        .query_row([food_id], |row| row.get(0))?;
    let mut insert = conn.prepare_cached(
        "INSERT INTO portions (id, food_id, name, grams, is_label_serving, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (position, portion) in portions.iter().enumerate() {
        insert.execute(params![
            Uuid::now_v7().to_string(),
            food_id,
            portion.name,
            portion.grams,
            portion.is_label_serving,
            start + position
        ])?;
    }
    Ok(())
}

fn insert_barcodes(conn: &Connection, food_id: &str, barcodes: &[String]) -> Result<()> {
    let mut insert =
        conn.prepare_cached("INSERT OR IGNORE INTO barcodes (gtin, food_id) VALUES (?1, ?2)")?;
    for gtin in barcodes {
        insert.execute(params![gtin, food_id])?;
    }
    Ok(())
}

/// Match archived servings by name, including revisions previously left
/// unchanged. Direct gram/ounce logs retain their mass.
pub fn remap_logged_portions(conn: &Connection, user_id: &str, food_id: &str) -> Result<()> {
    for after in portions(conn, food_id)? {
        conn.execute("UPDATE log_entries SET portion_id=?1, grams=quantity * ?2,
            updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
            WHERE user_id=?3 AND food_id=?4 AND deleted_at IS NULL
            AND portion_id IN (SELECT id FROM portions WHERE food_id=?4 AND name=?5 AND deleted_at IS NOT NULL)",
            params![after.id, after.grams, user_id, food_id, after.name])?;
    }
    Ok(())
}

/// Recalculate opted-in snapshots from the current food definition.
/// Logged mass stays fixed; changing the recipe or label changes nutrient
/// values, not how much food the user recorded eating.
pub fn refresh_history(conn: &Connection, user_id: &str, food_id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM log_nutrients WHERE entry_id IN
        (SELECT id FROM log_entries WHERE user_id=?1 AND food_id=?2 AND deleted_at IS NULL)",
        params![user_id, food_id],
    )?;
    conn.execute(
        "INSERT INTO log_nutrients(entry_id,nutrient_key,amount)
        SELECT e.id, n.nutrient_key, n.amount_per_100g * e.grams / 100.0
        FROM log_entries e JOIN food_nutrients n ON n.food_id=e.food_id
        WHERE e.user_id=?1 AND e.food_id=?2 AND e.deleted_at IS NULL",
        params![user_id, food_id],
    )?;
    Ok(())
}

/// Turns free text into an FTS5 query: every word must match as a prefix.
pub fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{}\"*", word.to_lowercase()))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// The lowercase first word, for ranking names that lead with it.
pub(crate) fn first_search_word(input: &str) -> String {
    input
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| !word.is_empty())
        .unwrap_or_default()
        .to_lowercase()
}

/// Full-text search over food names, brands and aliases, best match first.
///
/// Ranking: foods whose name *starts with* the first search word ("Egg,
/// whole" for "egg", not "Eggplant"), then shorter names (generic before
/// elaborate), then FTS relevance.
pub fn search_foods(conn: &Connection, input: &str, limit: usize) -> Result<Vec<FoodSummary>> {
    let Some(query) = fts_query(input) else {
        return Ok(Vec::new());
    };
    let first = first_search_word(input);
    conn.prepare_cached(
        "SELECT f.id, f.name, f.brand, f.source
         FROM foods_fts
         JOIN foods f ON f.seq = foods_fts.rowid
         WHERE foods_fts MATCH ?1 AND f.deleted_at IS NULL AND f.library_hidden=0
         ORDER BY (lower(f.name) = ?3
                   OR lower(f.name) LIKE ?3 || ',%'
                   OR lower(f.name) LIKE ?3 || ' %') DESC,
                  length(f.name),
                  bm25(foods_fts, 10.0, 2.0, 1.0)
         LIMIT ?2",
    )?
    .query_map(params![query, limit, first], |row| {
        Ok(FoodSummary {
            id: row.get(0)?,
            name: row.get(1)?,
            brand: row.get(2)?,
            source: row.get(3)?,
        })
    })?
    .collect()
}

pub fn favorite_ids(conn: &Connection, user_id: &str) -> Result<Vec<String>> {
    conn.prepare_cached("SELECT v.food_id FROM favorite_foods v JOIN foods f ON f.id=v.food_id WHERE v.user_id=?1 AND f.deleted_at IS NULL ORDER BY v.food_id")?
        .query_map([user_id], |row| row.get(0))?.collect()
}

/// Live shared catalogue foods or the caller's private foods, including
/// hidden history dependencies. An ID alone never grants access.
pub fn available_to(conn: &Connection, user_id: &str, food_id: &str) -> Result<bool> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM foods WHERE id=?1 AND deleted_at IS NULL AND (user_id IS NULL OR user_id=?2))",
        params![food_id,user_id], |row| row.get(0))
}

pub fn set_favorite(
    conn: &Connection,
    user_id: &str,
    food_id: &str,
    favorite: bool,
) -> Result<bool> {
    if !available_to(conn, user_id, food_id)? {
        return Ok(false);
    }
    if favorite {
        conn.execute(
            "INSERT OR IGNORE INTO favorite_foods(user_id,food_id) VALUES (?1,?2)",
            params![user_id, food_id],
        )?;
    } else {
        conn.execute(
            "DELETE FROM favorite_foods WHERE user_id=?1 AND food_id=?2",
            params![user_id, food_id],
        )?;
    }
    Ok(true)
}

/// Search exclusions do not change catalogue visibility or diary history.
pub fn hidden_search_ids(conn: &Connection, user_id: &str) -> Result<Vec<String>> {
    conn.prepare_cached(
        "SELECT food_id FROM hidden_search_foods WHERE user_id=?1 ORDER BY food_id",
    )?
    .query_map([user_id], |row| row.get(0))?
    .collect()
}

pub fn hide_search_food(conn: &Connection, user_id: &str, food_id: &str) -> Result<bool> {
    if !available_to(conn, user_id, food_id)? {
        return Ok(false);
    }
    conn.execute(
        "INSERT OR IGNORE INTO hidden_search_foods(user_id,food_id) VALUES (?1,?2)",
        params![user_id, food_id],
    )?;
    Ok(true)
}

/// Restore just this owner's exclusion; unrelated exclusions stay intact.
pub fn restore_search_food(conn: &Connection, user_id: &str, food_id: &str) -> Result<bool> {
    if !available_to(conn, user_id, food_id)? {
        return Ok(false);
    }
    conn.execute(
        "DELETE FROM hidden_search_foods WHERE user_id=?1 AND food_id=?2",
        params![user_id, food_id],
    )?;
    Ok(true)
}

pub fn restore_search_foods(conn: &Connection, user_id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM hidden_search_foods WHERE user_id=?1",
        [user_id],
    )?;
    Ok(())
}

/// SQL that is true when food `f` records all four core macros, explicit
/// zeros included; logging searches require them.
macro_rules! has_core_macros_sql {
    () => {
        "(SELECT count(DISTINCT nutrient_key) FROM food_nutrients
          WHERE food_id=f.id AND nutrient_key IN ('energy','protein','carbohydrate','fat')
            AND amount_per_100g >= 0) = 4"
    };
}

/// SQL search group of food `f`: 0 personal (custom, recipe, import),
/// 1 common catalogue, 2 branded catalogue.
macro_rules! search_category_sql {
    () => {
        "(CASE WHEN f.source IN ('custom', 'recipe', 'import') THEN 0
               WHEN f.source = 'off' OR (f.source = 'usda' AND
                 (f.catalogue = 'branded' OR (f.catalogue IS NULL AND
                 (f.brand IS NOT NULL OR EXISTS (SELECT 1 FROM barcodes b WHERE b.food_id = f.id)))))
                 THEN 2 ELSE 1 END)"
    };
}

/// SQL conditions every search applies to food `f` before its limits: not
/// excluded by the owner, from a requested source (any, when the
/// comma-separated list is empty), and with core macros when required.
/// Arguments name the owner, sources and complete-macros parameters.
macro_rules! search_filters_sql {
    ($owner:literal, $sources:literal, $complete_macros:literal) => {
        concat!(
            "NOT EXISTS (SELECT 1 FROM hidden_search_foods hidden
                         WHERE hidden.user_id=",
            $owner,
            " AND hidden.food_id=f.id)
             AND (",
            $sources,
            " = '' OR instr(',' || ",
            $sources,
            " || ',', ',' || f.source || ',') > 0)
             AND (",
            $complete_macros,
            " = 0 OR ",
            $crate::foods::has_core_macros_sql!(),
            ")"
        )
    };
}

/// SQL true when food `f`'s name leads with the first search word
/// parameter: "Egg, whole" and "Egg white" for "egg", not "Eggplant".
macro_rules! leads_with_sql {
    ($first:literal) => {
        concat!(
            "(lower(f.name) = ",
            $first,
            " OR lower(f.name) LIKE ",
            $first,
            " || ',%' OR lower(f.name) LIKE ",
            $first,
            " || ' %')"
        )
    };
}
pub(crate) use {has_core_macros_sql, leads_with_sql, search_category_sql, search_filters_sql};

/// Search results split into custom, common and branded foods.
#[derive(Debug, Default, PartialEq)]
pub struct SearchGroups {
    pub custom: Vec<FoodSummary>,
    pub common: Vec<FoodSummary>,
    pub branded: Vec<FoodSummary>,
    /// Total uses, nearby clock-time uses, and latest use for returned matches.
    pub usage: std::collections::HashMap<String, (u64, u64, Option<String>)>,
}

/// Search each group independently so a large branded catalogue cannot
/// consume the result budget intended for generic foods. Older FDC rows
/// without dataset provenance fall back to brand/barcode classification.
#[derive(Clone, Copy, Debug)]
pub struct SearchQuery<'a> {
    pub user_id: &'a str,
    pub input: &'a str,
    pub limit_per_group: usize,
    pub sources: &'a [&'a str],
    pub minute: Option<u16>,
    pub complete_macros: bool,
}

impl<'a> SearchQuery<'a> {
    /// Repair/describe searches allow incomplete foods by default. Logging
    /// callers opt into all four known core macros, including explicit zeros.
    pub fn new(user_id: &'a str, input: &'a str, limit_per_group: usize) -> Self {
        Self {
            user_id,
            input,
            limit_per_group,
            sources: &[],
            minute: None,
            complete_macros: false,
        }
    }
}

/// Filter before group limits; rank favorites, nearby clock-time uses and
/// overall history before lexical relevance. No policy is hidden in wrappers.
pub fn search_groups(conn: &Connection, search: &SearchQuery<'_>) -> Result<SearchGroups> {
    let SearchQuery {
        user_id,
        input,
        limit_per_group,
        sources,
        minute,
        complete_macros,
    } = *search;
    let Some(query) = fts_query(input) else {
        return Ok(SearchGroups::default());
    };
    let time_counts = match minute {
        Some(minute) => {
            serde_json::to_string(&crate::diary::time_use_counts(conn, user_id, minute)?)
                .map_err(|_| rusqlite::Error::InvalidQuery)?
        }
        None => "{}".into(),
    };
    let filter = sources.join(",");
    let first = first_search_word(input);
    let mut groups = SearchGroups::default();
    let mut stmt = conn.prepare_cached(concat!(
        "SELECT f.id, f.name, f.brand, f.source,
                COALESCE(history.uses, 0), COALESCE(time_history.value, 0), history.last_used
         FROM foods_fts JOIN foods f ON f.seq = foods_fts.rowid
         LEFT JOIN (SELECT food_id, count(*) AS uses, max(eaten_at) AS last_used
                    FROM log_entries WHERE user_id = ?5 AND deleted_at IS NULL
                    GROUP BY food_id) history ON history.food_id = f.id
         LEFT JOIN json_each(?7) time_history ON time_history.key=f.id
         LEFT JOIN favorite_foods favorite ON favorite.food_id=f.id AND favorite.user_id=?5
         WHERE foods_fts MATCH ?1 AND f.deleted_at IS NULL AND f.library_hidden=0 AND (f.user_id IS NULL OR f.user_id=?5)
           AND ",
        search_filters_sql!("?5", "?6", "?8"),
        "
           AND ",
        search_category_sql!(),
        " = ?2
         ORDER BY (favorite.food_id IS NOT NULL) DESC,
                  COALESCE(time_history.value, 0) DESC,
                  (history.uses IS NOT NULL) DESC,
                  history.uses DESC, history.last_used DESC,
                  ",
        leads_with_sql!("?3"),
        " DESC,
                  CASE WHEN f.source = 'cnf' THEN 0 ELSE 1 END,
                  length(f.name), bm25(foods_fts, 10.0, 2.0, 1.0)
         LIMIT ?4"
    ))?;
    for (category, destination) in [
        (0, &mut groups.custom),
        (1, &mut groups.common),
        (2, &mut groups.branded),
    ] {
        let rows = stmt.query_map(
            params![
                query,
                category,
                first,
                limit_per_group,
                user_id,
                filter,
                time_counts,
                complete_macros
            ],
            |row| {
                Ok((
                    FoodSummary {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        brand: row.get(2)?,
                        source: row.get(3)?,
                    },
                    (
                        row.get::<_, u64>(4)?,
                        row.get::<_, u64>(5)?,
                        row.get::<_, Option<String>>(6)?,
                    ),
                ))
            },
        )?;
        for row in rows {
            let (food, usage) = row?;
            groups.usage.insert(food.id.clone(), usage);
            destination.push(food);
        }
    }
    Ok(groups)
}

/// Search each source separately, in the given order, so every source keeps
/// its own group budget instead of competing for one shared limit.
pub fn search_each_source(
    conn: &Connection,
    search: &SearchQuery<'_>,
    sources: &[&str],
) -> Result<SearchGroups> {
    let mut groups = SearchGroups::default();
    for source in sources {
        let found = search_groups(
            conn,
            &SearchQuery {
                sources: std::slice::from_ref(source),
                ..*search
            },
        )?;
        groups.custom.extend(found.custom);
        groups.common.extend(found.common);
        groups.branded.extend(found.branded);
        groups.usage.extend(found.usage);
    }
    Ok(groups)
}

/// Recorded per-100 g core macros (energy, protein, carbohydrate, fat) of
/// the given foods, in one query; unrecorded values are simply absent.
pub fn core_macros(
    conn: &Connection,
    food_ids: &[&str],
) -> Result<std::collections::HashMap<String, Vec<(String, f64)>>> {
    let ids = serde_json::to_string(food_ids).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let mut macros = std::collections::HashMap::<String, Vec<(String, f64)>>::new();
    let mut stmt = conn.prepare_cached(
        "SELECT food_id, nutrient_key, amount_per_100g FROM food_nutrients
         WHERE food_id IN (SELECT value FROM json_each(?1))
           AND nutrient_key IN ('energy','protein','carbohydrate','fat')
         ORDER BY food_id, nutrient_key",
    )?;
    let rows = stmt.query_map([ids], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    for row in rows {
        let (food, key, amount): (String, String, f64) = row?;
        macros.entry(food).or_default().push((key, amount));
    }
    Ok(macros)
}

/// Foods with the given normalised GTIN.
pub fn foods_by_barcode(conn: &Connection, gtin: &str) -> Result<Vec<FoodSummary>> {
    conn.prepare_cached(
        "SELECT f.id, f.name, f.brand, f.source
         FROM barcodes b JOIN foods f ON f.id = b.food_id
         WHERE b.gtin = ?1 AND f.deleted_at IS NULL",
    )?
    .query_map([gtin], |row| {
        Ok(FoodSummary {
            id: row.get(0)?,
            name: row.get(1)?,
            brand: row.get(2)?,
            source: row.get(3)?,
        })
    })?
    .collect()
}

/// Barcode candidates for this user: their corrections precede public
/// catalogue entries, without exposing another user's custom foods.
pub fn barcode_matches_for_user(
    conn: &Connection,
    user_id: &str,
    gtin: &str,
) -> Result<Vec<FoodSummary>> {
    conn.prepare_cached(
        "SELECT f.id, f.name, f.brand, f.source
         FROM barcodes b JOIN foods f ON f.id = b.food_id
         WHERE b.gtin = ?1 AND f.deleted_at IS NULL
           AND (f.user_id IS NULL OR f.user_id = ?2)
         ORDER BY (f.source = 'custom' AND f.user_id = ?2) DESC,
                  (f.source = 'off') DESC, f.created_at DESC, f.id DESC",
    )?
    .query_map(params![gtin, user_id], |row| {
        Ok(FoodSummary {
            id: row.get(0)?,
            name: row.get(1)?,
            brand: row.get(2)?,
            source: row.get(3)?,
        })
    })?
    .collect()
}

/// A food's live portions, in their stored order.
/// Stored detail metadata visible to this owner, or a reference catalogue.
#[derive(Debug, PartialEq)]
pub struct DetailMetadata {
    pub name: String,
    pub brand: Option<String>,
    pub portion_reference: Option<String>,
}

/// A reconstruction ingredient must be visible in Library (not a hidden
/// export snapshot), live, and shared catalogue or owned by the requester.
pub fn library_ingredient_available(conn: &Connection, user_id: &str, id: &str) -> Result<bool> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM foods WHERE id=?1 AND (user_id IS NULL OR user_id=?2) AND deleted_at IS NULL AND library_hidden=0)",
        params![id,user_id], |row|row.get(0))
}

/// Read the classifier's exact projection; missing/inaccessible IDs keep
/// QueryReturnedNoRows so the caller preserves its existing 400 mapping.
pub fn summary_for_owner(conn: &Connection, user_id: &str, id: &str) -> Result<FoodSummary> {
    conn.query_row("SELECT id,name,brand,source FROM foods WHERE id=?1 AND deleted_at IS NULL AND (user_id IS NULL OR user_id=?2)",
        params![id,user_id], |row|Ok(FoodSummary { id:row.get(0)?, name:row.get(1)?, brand:row.get(2)?, source:row.get(3)? }))
}

/// A live USDA FoodData Central food by its FDC ID, if the catalogue has it.
pub fn usda_food(conn: &Connection, fdc_id: &str) -> Result<Option<FoodSummary>> {
    conn.query_row("SELECT id,name,brand,source FROM foods WHERE source='usda' AND source_id=?1 AND deleted_at IS NULL",
        [fdc_id], |row|Ok(FoodSummary { id:row.get(0)?, name:row.get(1)?, brand:row.get(2)?, source:row.get(3)? }))
        .optional()
}

/// Serving lookup deliberately returns None for unavailable IDs (HTTP 404).
pub fn name_and_brand_for_owner(
    conn: &Connection,
    user_id: &str,
    id: &str,
) -> Result<Option<(String, Option<String>)>> {
    conn.query_row("SELECT name,brand FROM foods WHERE id=?1 AND deleted_at IS NULL AND (user_id IS NULL OR user_id=?2)",
        params![id,user_id], |row|Ok((row.get(0)?,row.get(1)?))).optional()
}

pub fn detail_metadata(
    conn: &Connection,
    user_id: &str,
    food_id: &str,
) -> Result<Option<DetailMetadata>> {
    conn.query_row(
        "SELECT name,brand,portion_reference FROM foods WHERE id=?1 AND deleted_at IS NULL AND (user_id IS NULL OR user_id=?2)",
        params![food_id, user_id],
        |row| Ok(DetailMetadata {
            name: row.get(0)?,
            brand: row.get(1)?,
            portion_reference: row.get(2)?,
        }),
    ).optional()
}

pub fn barcodes(conn: &Connection, food_id: &str) -> Result<Vec<String>> {
    conn.prepare_cached("SELECT gtin FROM barcodes WHERE food_id=?1")?
        .query_map([food_id], |row| row.get(0))?
        .collect()
}

pub fn portions(conn: &Connection, food_id: &str) -> Result<Vec<Portion>> {
    conn.prepare_cached(
        "SELECT id, name, grams, is_label_serving FROM portions
         WHERE food_id = ?1 AND deleted_at IS NULL ORDER BY position",
    )?
    .query_map([food_id], |row| {
        Ok(Portion {
            id: row.get(0)?,
            name: row.get(1)?,
            grams: row.get(2)?,
            is_label_serving: row.get(3)?,
        })
    })?
    .collect()
}

/// Choose the most recently logged portion, then label serving, then
/// a household portion, then a volume, finally virtual 1 g.
pub fn default_portion(conn: &Connection, user_id: &str, food_id: &str) -> Result<Option<Portion>> {
    let last_id =
        crate::diary::last_used(conn, &crate::diary::UsageQuery::latest(user_id, food_id))?
            .map(|usage| usage.portion_id);
    default_portion_for_usage(conn, food_id, last_id.as_deref())
}

pub fn default_portion_for_usage(
    conn: &Connection,
    food_id: &str,
    last_id: Option<&str>,
) -> Result<Option<Portion>> {
    let mut available = portions(conn, food_id)?;
    available.push(Portion {
        id: GRAMS_1_ID.into(),
        name: "1 g".into(),
        grams: 1.0,
        is_label_serving: false,
    });
    available.push(Portion {
        id: OUNCES_1_ID.into(),
        name: "1 oz".into(),
        grams: GRAMS_PER_OUNCE,
        is_label_serving: false,
    });
    available.push(Portion {
        id: GRAMS_100_ID.into(),
        name: "100 g".into(),
        grams: 100.0,
        is_label_serving: false,
    });
    if let Some(portion) = available.iter().find(|p| Some(p.id.as_str()) == last_id) {
        return Ok(Some(portion.clone()));
    }
    Ok(available.into_iter().min_by_key(|p| {
        (
            [GRAMS_1_ID, OUNCES_1_ID, GRAMS_100_ID].contains(&p.id.as_str()),
            !p.is_label_serving,
            if p.id == GRAMS_1_ID {
                0
            } else if p.id == OUNCES_1_ID {
                1
            } else {
                tracker_core::portions::display_rank(&p.name)
            },
        )
    }))
}

/// A food's nutrient amounts per 100 g, in label display order.
pub fn nutrients(conn: &Connection, food_id: &str) -> Result<Vec<(String, f64)>> {
    conn.prepare_cached(
        "SELECT fn.nutrient_key, fn.amount_per_100g
         FROM food_nutrients fn JOIN nutrients n ON n.key = fn.nutrient_key
         WHERE fn.food_id = ?1 ORDER BY n.display_order",
    )?
    .query_map([food_id], |row| Ok((row.get(0)?, row.get(1)?)))?
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    fn banana() -> NewFood {
        NewFood {
            source: FoodSource::Cnf,
            source_id: Some("1".into()),
            name: "Banana, raw".into(),
            brand: None,
            aliases: Some("plantain-free fruit".into()),
            nutrients: vec![("protein", 1.09), ("energy", 89.0)],
            portions: vec![
                NewPortion {
                    name: "1 medium".into(),
                    grams: 118.0,
                    is_label_serving: false,
                },
                NewPortion {
                    name: "1 small".into(),
                    grams: 101.0,
                    is_label_serving: false,
                },
            ],
            barcodes: vec!["00000000000017".into()],
        }
    }

    #[test]
    fn proposal_food_reads_preserve_projection_visibility_and_missing_outcomes() {
        let conn = crate::test_support::memory(&["owner", "other"]);
        conn.execute_batch(
            "INSERT INTO foods(id,user_id,source,name,brand,library_hidden,deleted_at) VALUES
            ('shared',NULL,'cnf','Shared',NULL,0,NULL),
            ('owned','owner','custom','Owned','Brand',0,NULL),
            ('hidden','owner','import','Hidden',NULL,1,NULL),
            ('deleted','owner','custom','Deleted',NULL,0,'gone');",
        )
        .unwrap();
        for (user, id, name, brand) in [
            ("other", "shared", "Shared", None),
            ("owner", "owned", "Owned", Some("Brand")),
            ("owner", "hidden", "Hidden", None),
        ] {
            let summary = summary_for_owner(&conn, user, id).unwrap();
            assert_eq!(summary.id, id);
            assert_eq!(summary.name, name);
            assert_eq!(summary.brand.as_deref(), brand);
            assert_eq!(
                name_and_brand_for_owner(&conn, user, id).unwrap(),
                Some((name.into(), brand.map(str::to_string)))
            );
        }
        for (user, id) in [
            ("other", "owned"),
            ("other", "hidden"),
            ("owner", "deleted"),
            ("owner", "missing"),
        ] {
            assert!(matches!(
                summary_for_owner(&conn, user, id),
                Err(rusqlite::Error::QueryReturnedNoRows)
            ));
            assert_eq!(name_and_brand_for_owner(&conn, user, id).unwrap(), None);
        }
    }

    #[test]
    fn detail_metadata_preserves_reference_and_owner_visibility() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('owner'), ('other')", [])
            .unwrap();
        let id = insert_food(&conn, &banana()).unwrap().unwrap();
        assert_eq!(barcodes(&conn, &id).unwrap(), vec!["00000000000017"]);
        assert_eq!(
            detail_metadata(&conn, "other", &id).unwrap().unwrap().name,
            "Banana, raw"
        );
        conn.execute(
            "UPDATE foods SET user_id='owner', portion_reference='{}' WHERE id=?1",
            [&id],
        )
        .unwrap();
        assert!(detail_metadata(&conn, "other", &id).unwrap().is_none());
        assert_eq!(
            detail_metadata(&conn, "owner", &id)
                .unwrap()
                .unwrap()
                .portion_reference
                .as_deref(),
            Some("{}")
        );
        conn.execute("UPDATE foods SET deleted_at='now' WHERE id=?1", [&id])
            .unwrap();
        assert!(detail_metadata(&conn, "owner", &id).unwrap().is_none());
        assert!(
            detail_metadata(&conn, "owner", "missing")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn search_query_defaults_preserve_repair_capabilities() {
        let query = SearchQuery::new("owner", "banana", 5);
        assert_eq!(query.user_id, "owner");
        assert_eq!(query.input, "banana");
        assert_eq!(query.limit_per_group, 5);
        assert!(query.sources.is_empty());
        assert_eq!(query.minute, None);
        assert!(!query.complete_macros);
    }

    #[test]
    fn logging_search_requires_explicit_core_macros_before_limits() {
        let conn = open_in_memory().unwrap();
        let incomplete = insert_food(&conn, &banana()).unwrap().unwrap();
        let mut complete = banana();
        complete.source_id = Some("2".into());
        complete.name = "Banana complete".into();
        complete.nutrients = vec![
            ("energy", 89.0),
            ("protein", 1.0),
            ("carbohydrate", 22.0),
            ("fat", 0.0),
        ];
        let complete_id = insert_food(&conn, &complete).unwrap().unwrap();
        let found = search_groups(
            &conn,
            &SearchQuery {
                sources: &[],
                minute: None,
                complete_macros: true,
                ..SearchQuery::new("user", "banana", 1)
            },
        )
        .unwrap();
        assert_eq!(found.common.len(), 1);
        assert_eq!(found.common[0].id, complete_id);
        let repair = search_groups(
            &conn,
            &SearchQuery {
                sources: &[],
                minute: None,
                ..SearchQuery::new("user", "banana", 20)
            },
        )
        .unwrap();
        assert!(repair.common.iter().any(|food| food.id == incomplete));
        conn.execute(
            "DELETE FROM food_nutrients WHERE food_id=?1 AND nutrient_key='fat'",
            [&complete_id],
        )
        .unwrap();
        assert!(
            search_groups(
                &conn,
                &SearchQuery {
                    sources: &[],
                    minute: None,
                    complete_macros: true,
                    ..SearchQuery::new("user", "banana", 20)
                }
            )
            .unwrap()
            .common
            .is_empty()
        );
    }

    #[test]
    fn barcode_candidates_put_own_custom_correction_before_catalogue() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('a'), ('b')", [])
            .unwrap();
        let mut product = banana();
        product.source = FoodSource::OpenFoodFacts;
        insert_food(&conn, &product).unwrap();
        let own = crate::custom_foods::create(
            &mut conn,
            &crate::custom_foods::CreateCustomFood::new(
                "a",
                &crate::custom_foods::CustomFood {
                    name: "Corrected banana",
                    brand: None,
                    nutrients: &[],
                    portions: &[],
                    barcodes: &["00000000000017"],
                },
            ),
        )
        .unwrap();
        crate::custom_foods::create(
            &mut conn,
            &crate::custom_foods::CreateCustomFood::new(
                "b",
                &crate::custom_foods::CustomFood {
                    name: "Other user's banana",
                    brand: None,
                    nutrients: &[],
                    portions: &[],
                    barcodes: &["00000000000017"],
                },
            ),
        )
        .unwrap();
        let found = barcode_matches_for_user(&conn, "a", "00000000000017").unwrap();
        assert_eq!(found[0].id, own);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn core_macros_are_batched_and_leave_unrecorded_values_absent() {
        let conn = open_in_memory().unwrap();
        let banana = insert_food(&conn, &banana()).unwrap().unwrap();
        set_nutrient(&conn, &banana, "fat", 0.0).unwrap();
        set_nutrient(&conn, &banana, "sodium", 1.0).unwrap();
        let macros = core_macros(&conn, &[&banana, "missing"]).unwrap();
        assert_eq!(
            macros[&banana],
            [
                ("energy".into(), 89.0),
                ("fat".into(), 0.0),
                ("protein".into(), 1.09)
            ]
        );
        assert!(!macros.contains_key("missing"));
        assert!(core_macros(&conn, &[]).unwrap().is_empty());
    }

    #[test]
    fn virtual_100g_portion_requires_a_live_food() {
        let conn = open_in_memory().unwrap();
        let id = insert_food(&conn, &banana()).unwrap().unwrap();
        assert_eq!(grams_per_portion(&conn, &id, GRAMS_100_ID).unwrap(), 100.0);
        assert_eq!(grams_per_portion(&conn, &id, GRAMS_1_ID).unwrap(), 1.0);
        assert_eq!(
            grams_per_portion(&conn, &id, OUNCES_1_ID).unwrap(),
            GRAMS_PER_OUNCE
        );
        assert_eq!(virtual_portion(GRAMS_PER_OUNCE * 2.0, 2.0), OUNCES_1_ID);
        assert!(grams_per_portion(&conn, "missing", GRAMS_100_ID).is_err());
    }

    #[test]
    fn builds_prefix_queries() {
        assert_eq!(
            fts_query("Medium banana!").as_deref(),
            Some("\"medium\"* \"banana\"*")
        );
        assert_eq!(fts_query("  -- "), None);
    }

    #[test]
    fn inserts_and_finds_by_prefix() {
        let conn = open_in_memory().unwrap();
        insert_food(&conn, &banana()).unwrap().unwrap();
        let found = search_foods(&conn, "bana", 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Banana, raw");
        assert_eq!(found[0].source, "cnf");
    }

    #[test]
    fn ranks_names_starting_with_the_first_word_first() {
        let conn = open_in_memory().unwrap();
        for (id, name) in [
            ("1", "Eggplant, raw"),
            ("2", "Bagel, egg"),
            ("3", "Egg, whole, raw"),
        ] {
            insert_food(
                &conn,
                &NewFood {
                    source_id: Some(id.into()),
                    name: name.into(),
                    aliases: None,
                    ..banana()
                },
            )
            .unwrap();
        }
        let names: Vec<_> = search_foods(&conn, "egg", 10)
            .unwrap()
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(names[0], "Egg, whole, raw");
    }

    #[test]
    fn catalogue_identifies_usda_branded_foods_without_barcodes() {
        let conn = open_in_memory().unwrap();
        let mut food = banana();
        food.source = FoodSource::Usda;
        food.barcodes.clear();
        let id = insert_food(&conn, &food).unwrap().unwrap();
        set_catalogue(&conn, &id, true).unwrap();
        let groups = search_groups(&conn, &SearchQuery::new("user", "banana", 10)).unwrap();
        assert_eq!(groups.branded.len(), 1);
        assert!(groups.common.is_empty());
        set_catalogue(&conn, &id, false).unwrap();
        let groups = search_groups(&conn, &SearchQuery::new("user", "banana", 10)).unwrap();
        assert_eq!(groups.common.len(), 1);
    }

    #[test]
    fn default_portion_prefers_last_used_over_label_serving() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let mut food = banana();
        food.portions[1].is_label_serving = true;
        let id = insert_food(&conn, &food).unwrap().unwrap();
        assert_eq!(
            default_portion(&conn, "user", &id).unwrap().unwrap().name,
            "1 small"
        );
        let medium = portions(&conn, &id).unwrap().remove(0);
        conn.execute("INSERT INTO log_entries(id,user_id,food_id,portion_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','user',?1,?2,1,118,'2026-01-01T12:00:00Z','2026-01-01','UTC')",
            params![id, medium.id]).unwrap();
        assert_eq!(
            default_portion(&conn, "user", &id).unwrap().unwrap().name,
            "1 medium"
        );
        conn.execute(
            "UPDATE log_entries SET portion_id = NULL WHERE id = 'entry'",
            [],
        )
        .unwrap();
        assert_eq!(
            default_portion(&conn, "user", &id).unwrap().unwrap().id,
            GRAMS_100_ID
        );
        conn.execute(
            "UPDATE log_entries SET quantity = 118, grams = 118 WHERE id = 'entry'",
            [],
        )
        .unwrap();
        assert_eq!(
            default_portion(&conn, "user", &id).unwrap().unwrap().id,
            GRAMS_1_ID
        );
        conn.execute(
            "UPDATE log_entries SET deleted_at = '2026-01-02' WHERE id = 'entry'",
            [],
        )
        .unwrap();
        assert_eq!(
            default_portion(&conn, "user", &id).unwrap().unwrap().name,
            "1 small"
        );
    }

    #[test]
    fn groups_keep_branded_results_from_crowding_out_common_foods() {
        let conn = open_in_memory().unwrap();
        let mut generic = banana();
        generic.barcodes.clear();
        insert_food(&conn, &generic).unwrap();
        for i in 0..4 {
            insert_food(
                &conn,
                &NewFood {
                    source: FoodSource::OpenFoodFacts,
                    source_id: Some(format!("off-{i}")),
                    name: format!("Banana bar {i}"),
                    ..banana()
                },
            )
            .unwrap();
        }
        let found = search_groups(&conn, &SearchQuery::new("user", "banana", 2)).unwrap();
        assert_eq!(found.common.len(), 1);
        assert_eq!(found.common[0].name, "Banana, raw");
        assert_eq!(found.branded.len(), 2);
        assert!(found.custom.is_empty());
    }

    #[test]
    fn search_exclusions_are_owner_scoped_reversible_and_filter_before_limits() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other')")
            .unwrap();
        let a = insert_food(&conn, &banana()).unwrap().unwrap();
        let b = insert_food(
            &conn,
            &NewFood {
                source_id: Some("second-banana".into()),
                name: "Banana alternative".into(),
                ..banana()
            },
        )
        .unwrap()
        .unwrap();
        set_favorite(&conn, "user", &a, true).unwrap();
        assert!(hide_search_food(&conn, "user", &a).unwrap());
        assert!(hide_search_food(&conn, "user", &a).unwrap());
        assert!(!hide_search_food(&conn, "user", "missing").unwrap());
        assert_eq!(hidden_search_ids(&conn, "user").unwrap(), vec![a.clone()]);
        assert_eq!(
            search_groups(&conn, &SearchQuery::new("user", "banana", 1))
                .unwrap()
                .common[0]
                .id,
            b
        );
        assert_eq!(
            search_groups(&conn, &SearchQuery::new("other", "banana", 1))
                .unwrap()
                .common[0]
                .id,
            a
        );
        assert!(available_to(&conn, "user", &a).unwrap());
        assert_eq!(favorite_ids(&conn, "user").unwrap(), vec![a.clone()]);
        restore_search_foods(&conn, "other").unwrap();
        assert_eq!(hidden_search_ids(&conn, "user").unwrap(), vec![a.clone()]);
        restore_search_foods(&conn, "user").unwrap();
        assert_eq!(
            search_groups(&conn, &SearchQuery::new("user", "banana", 1))
                .unwrap()
                .common[0]
                .id,
            a
        );
    }

    #[test]
    fn restoring_one_search_exclusion_leaves_other_foods_and_owners_untouched() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,user_id,source,name,deleted_at) VALUES
                ('a',NULL,'cnf','Public food',NULL),('b','user','custom','Private food',NULL),
                ('foreign','other','custom','Other food',NULL),('deleted','user','custom','Deleted','gone');
            INSERT INTO hidden_search_foods(user_id,food_id) VALUES
                ('user','a'),('user','b'),('other','a'),('other','foreign'),('user','deleted');").unwrap();
        assert!(!restore_search_food(&conn, "user", "foreign").unwrap());
        assert!(!restore_search_food(&conn, "user", "deleted").unwrap());
        assert!(!restore_search_food(&conn, "user", "missing").unwrap());
        assert!(restore_search_food(&conn, "user", "a").unwrap());
        assert!(restore_search_food(&conn, "user", "a").unwrap());
        assert_eq!(
            hidden_search_ids(&conn, "user").unwrap(),
            vec!["b", "deleted"]
        );
        assert_eq!(
            hidden_search_ids(&conn, "other").unwrap(),
            vec!["a", "foreign"]
        );
        assert!(restore_search_food(&conn, "user", "b").unwrap());
        assert_eq!(hidden_search_ids(&conn, "user").unwrap(), vec!["deleted"]);
    }

    #[test]
    fn favorites_are_user_scoped_and_rank_before_history() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other')")
            .unwrap();
        let a = insert_food(
            &conn,
            &NewFood {
                source_id: Some("favorite-a".into()),
                name: "Banana long name".into(),
                ..banana()
            },
        )
        .unwrap()
        .unwrap();
        let b = insert_food(
            &conn,
            &NewFood {
                source_id: Some("favorite-b".into()),
                name: "Banana".into(),
                ..banana()
            },
        )
        .unwrap()
        .unwrap();
        assert!(set_favorite(&conn, "user", &a, true).unwrap());
        assert_eq!(
            search_groups(&conn, &SearchQuery::new("user", "banana", 1))
                .unwrap()
                .common[0]
                .id,
            a
        );
        assert_eq!(
            search_groups(&conn, &SearchQuery::new("other", "banana", 1))
                .unwrap()
                .common[0]
                .id,
            b
        );
        assert_eq!(favorite_ids(&conn, "user").unwrap(), vec![a.clone()]);
        set_favorite(&conn, "user", &a, false).unwrap();
        assert!(favorite_ids(&conn, "user").unwrap().is_empty());
    }

    #[test]
    fn meal_time_ranks_before_frequency_and_before_limit() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other')")
            .unwrap();
        let morning = insert_food(
            &conn,
            &NewFood {
                source_id: Some("morning".into()),
                ..banana()
            },
        )
        .unwrap()
        .unwrap();
        let evening = insert_food(
            &conn,
            &NewFood {
                source_id: Some("evening".into()),
                ..banana()
            },
        )
        .unwrap()
        .unwrap();
        for (id, food, user, time, deleted) in [
            ("m", &morning, "user", "2026-01-01T13:00:00Z", None),
            ("e1", &evening, "user", "2026-01-01T23:00:00Z", None),
            ("e2", &evening, "user", "2026-01-02T23:00:00Z", None),
            ("other", &evening, "other", "2026-01-02T13:00:00Z", None),
            (
                "deleted",
                &evening,
                "user",
                "2026-01-02T13:00:00Z",
                Some("deleted"),
            ),
        ] {
            conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone,deleted_at) VALUES (?1,?2,?3,1,100,?4,'2026-01-01','America/Toronto',?5)", params![id,user,food,time,deleted]).unwrap();
        }
        let first = |minute| {
            search_groups(
                &conn,
                &SearchQuery {
                    sources: &[],
                    minute: minute,
                    ..SearchQuery::new("user", "banana", 1)
                },
            )
            .unwrap()
            .common[0]
                .id
                .clone()
        };
        assert_eq!(first(Some(8 * 60)), morning);
        assert_eq!(first(Some(18 * 60)), evening);
        assert_eq!(first(None), evening);
        let ranked = search_groups(
            &conn,
            &SearchQuery {
                minute: Some(8 * 60),
                ..SearchQuery::new("user", "banana", 20)
            },
        )
        .unwrap();
        assert_eq!(
            ranked.usage[&morning],
            (1, 1, Some("2026-01-01T13:00:00Z".into()))
        );
        assert_eq!(
            ranked.usage[&evening],
            (2, 0, Some("2026-01-02T23:00:00Z".into()))
        );
        assert_eq!(crate::diary::clock_distance(23 * 60 + 30, 30), 60);
        assert_eq!(
            crate::diary::local_minute("2026-07-01T12:00:00Z", "America/Toronto"),
            Some(480)
        );
        assert_eq!(crate::diary::clock_minute("24:00"), None);
    }

    #[test]
    fn source_filter_applies_before_group_limit() {
        let conn = open_in_memory().unwrap();
        for i in 0..3 {
            insert_food(
                &conn,
                &NewFood {
                    name: format!("Banana {i}"),
                    source_id: Some(format!("usda-{i}")),
                    ..banana()
                },
            )
            .unwrap();
        }
        insert_food(
            &conn,
            &NewFood {
                source: FoodSource::Cnf,
                source_id: Some("cnf-1".into()),
                name: "Banana CNF".into(),
                ..banana()
            },
        )
        .unwrap();
        let found = search_groups(
            &conn,
            &SearchQuery {
                sources: &["cnf"],
                ..SearchQuery::new("user", "banana", 1)
            },
        )
        .unwrap();
        assert_eq!(found.common.len(), 1);
        assert_eq!(found.common[0].source, "cnf");
    }

    #[test]
    fn recently_logged_food_beats_unlogged_matches() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let first = insert_food(&conn, &banana()).unwrap().unwrap();
        let second = insert_food(
            &conn,
            &NewFood {
                source_id: Some("2".into()),
                name: "Banana, cooked".into(),
                ..banana()
            },
        )
        .unwrap()
        .unwrap();
        conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','user',?1,1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC')", [&second]).unwrap();
        let found = search_groups(&conn, &SearchQuery::new("user", "banana", 2)).unwrap();
        assert_eq!(found.common[0].id, second);
        assert_eq!(found.common[1].id, first);
    }

    #[test]
    fn energy_fallback_does_not_override_a_real_value() {
        let conn = open_in_memory().unwrap();
        let id = insert_food(&conn, &banana()).unwrap().unwrap();
        set_nutrient_if_missing(&conn, &id, "energy", 1.0).unwrap();
        set_nutrient_if_missing(&conn, &id, "fat", 0.3).unwrap();
        let all = nutrients(&conn, &id).unwrap();
        assert!(all.contains(&("energy".into(), 89.0)));
        assert!(all.contains(&("fat".into(), 0.3)));
    }

    #[test]
    fn appended_portions_follow_existing_ones() {
        let conn = open_in_memory().unwrap();
        let id = insert_food(&conn, &banana()).unwrap().unwrap();
        add_portions(
            &conn,
            &id,
            &[NewPortion {
                name: "1 large".into(),
                grams: 136.0,
                is_label_serving: false,
            }],
        )
        .unwrap();
        let names: Vec<_> = portions(&conn, &id)
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, ["1 medium", "1 small", "1 large"]);
    }

    #[test]
    fn searches_aliases_and_ignores_diacritics() {
        let conn = open_in_memory().unwrap();
        insert_food(
            &conn,
            &NewFood {
                name: "Crème brûlée".into(),
                ..banana()
            },
        )
        .unwrap();
        assert_eq!(search_foods(&conn, "creme brulee", 10).unwrap().len(), 1);
        assert_eq!(search_foods(&conn, "fruit", 10).unwrap().len(), 1);
    }

    #[test]
    fn skips_duplicates_from_the_same_source() {
        let conn = open_in_memory().unwrap();
        assert!(insert_food(&conn, &banana()).unwrap().is_some());
        assert!(insert_food(&conn, &banana()).unwrap().is_none());
    }

    #[test]
    fn returns_portions_nutrients_and_barcodes() {
        let conn = open_in_memory().unwrap();
        let id = insert_food(&conn, &banana()).unwrap().unwrap();

        let names: Vec<_> = portions(&conn, &id)
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, ["1 medium", "1 small"]);

        let keys: Vec<_> = nutrients(&conn, &id)
            .unwrap()
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(keys, ["energy", "protein"], "label order, not insert order");

        let by_barcode = foods_by_barcode(&conn, "00000000000017").unwrap();
        assert_eq!(by_barcode[0].id, id);
    }
}
