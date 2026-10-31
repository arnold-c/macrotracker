//! Search over the shared reference catalogue (USDA, CNF, Open Food Facts)
//! by text alone. History, favourites and meal times only rank foods the
//! owner has used, which `personal_search` returns separately, so this
//! query needs no history joins and runs once instead of once per source
//! and group.

use crate::foods::{
    FoodSummary, SearchGroups, SearchQuery, first_search_word, fts_query, leads_with_sql,
    search_category_sql, search_filters_sql,
};
use rusqlite::{Connection, Result, params};

/// Ranks each source and group separately: names leading with the first
/// search word, then shorter names, then full-text relevance.
const SEARCH: &str = concat!(
    "SELECT id, name, brand, source, category FROM (
       SELECT *, row_number() OVER (
                   PARTITION BY source, category
                   ORDER BY leads DESC, length(name), relevance, id) AS position
       FROM (
         SELECT f.id, f.name, f.brand, f.source, ",
    search_category_sql!(),
    " AS category, ",
    leads_with_sql!("?2"),
    " AS leads, bm25(foods_fts, 10.0, 2.0, 1.0) AS relevance
         FROM foods_fts JOIN foods f ON f.seq = foods_fts.rowid
         WHERE foods_fts MATCH ?1 AND f.user_id IS NULL
           AND f.deleted_at IS NULL AND f.library_hidden=0
           AND ",
    search_filters_sql!("?3", "?4", "?5"),
    "
       )
     )
     WHERE position <= ?6
     ORDER BY category, source, position"
);

/// Catalogue foods matching every search word as a prefix; owner-specific
/// only in honouring the owner's search exclusions.
pub fn search(conn: &Connection, search: &SearchQuery<'_>) -> Result<SearchGroups> {
    let Some(query) = fts_query(search.input) else {
        return Ok(SearchGroups::default());
    };
    let first = first_search_word(search.input);
    let mut groups = SearchGroups::default();
    let mut stmt = conn.prepare_cached(SEARCH)?;
    let rows = stmt.query_map(
        params![
            query,
            first,
            search.user_id,
            search.sources.join(","),
            search.complete_macros,
            search.limit_per_group
        ],
        |row| {
            Ok((
                FoodSummary {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    brand: row.get(2)?,
                    source: row.get(3)?,
                },
                row.get::<_, i64>(4)?,
            ))
        },
    )?;
    for row in rows {
        let (food, category) = row?;
        match category {
            0 => &mut groups.custom,
            1 => &mut groups.common,
            _ => &mut groups.branded,
        }
        .push(food);
    }
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foods::search_each_source;
    use crate::test_support::memory;

    fn food(conn: &Connection, id: &str, owner: Option<&str>, source: &str, name: &str) {
        conn.execute(
            "INSERT INTO foods(id,user_id,source,name) VALUES (?1,?2,?3,?4)",
            params![id, owner, source, name],
        )
        .unwrap();
    }

    fn ids(foods: &[FoodSummary]) -> Vec<&str> {
        foods.iter().map(|food| food.id.as_str()).collect()
    }

    #[test]
    fn returns_only_visible_catalogue_foods_without_history() {
        let conn = memory(&["user"]);
        for (id, owner, source, name) in [
            ("cnf", None, "cnf", "Banana, raw"),
            ("usda", None, "usda", "Banana, ripe"),
            ("off", None, "off", "Banana chips"),
            ("custom", Some("user"), "custom", "Banana smoothie"),
            ("deleted", None, "cnf", "Banana cake"),
            ("hidden", None, "cnf", "Banana peppers"),
        ] {
            food(&conn, id, owner, source, name);
        }
        conn.execute_batch(
            "UPDATE foods SET deleted_at='gone' WHERE id='deleted';
             INSERT INTO hidden_search_foods(user_id,food_id) VALUES ('user','hidden');
             INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
             VALUES ('entry','user','usda',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');",
        )
        .unwrap();
        let found = search(&conn, &SearchQuery::new("user", "banana", 20)).unwrap();
        assert!(found.custom.is_empty());
        assert_eq!(ids(&found.common), ["cnf", "usda"]);
        assert_eq!(ids(&found.branded), ["off"]);
        assert!(found.usage.is_empty());
        let cnf_only = SearchQuery {
            sources: &["cnf", "custom"],
            ..SearchQuery::new("user", "banana", 20)
        };
        assert_eq!(ids(&search(&conn, &cnf_only).unwrap().common), ["cnf"]);
    }

    #[test]
    fn matches_and_ranks_unused_foods_like_the_full_search() {
        let conn = memory(&["user"]);
        for (index, name) in [
            "Egg, whole",
            "Eggplant",
            "Egg white",
            "Scrambled egg",
            "Egg",
            "Egg noodles, enriched, cooked",
            "Egg salad sandwich",
        ]
        .into_iter()
        .enumerate()
        {
            for source in ["cnf", "usda", "off"] {
                food(&conn, &format!("{source}-{index}"), None, source, name);
            }
        }
        for input in ["egg", "eg", "egg w", "e", "plant", "-"] {
            for limit in [2, 20] {
                let query = SearchQuery::new("user", input, limit);
                let catalogue = search(&conn, &query).unwrap();
                let full = search_each_source(&conn, &query, &["usda", "cnf", "off"]).unwrap();
                let sorted = |foods: &[FoodSummary]| -> Vec<String> {
                    let mut ids: Vec<String> = foods.iter().map(|food| food.id.clone()).collect();
                    ids.sort();
                    ids
                };
                assert_eq!(sorted(&catalogue.common), sorted(&full.common), "{input}");
                assert_eq!(sorted(&catalogue.branded), sorted(&full.branded), "{input}");
                for source in ["usda", "cnf", "off"] {
                    let order = |groups: &SearchGroups| -> Vec<String> {
                        [&groups.common, &groups.branded]
                            .into_iter()
                            .flatten()
                            .filter(|food| food.source == source)
                            .map(|food| food.id.clone())
                            .collect()
                    };
                    assert_eq!(order(&catalogue), order(&full), "{input} {source}");
                }
            }
        }
    }

    #[test]
    fn filters_by_core_macros_before_each_source_and_group_limit() {
        let conn = memory(&["user"]);
        food(&conn, "short", None, "cnf", "Banana");
        food(&conn, "complete", None, "cnf", "Banana, raw");
        for key in ["energy", "protein", "carbohydrate", "fat"] {
            crate::foods::set_nutrient(&conn, "complete", key, 0.0).unwrap();
        }
        let query = SearchQuery::new("user", "banana", 1);
        assert_eq!(ids(&search(&conn, &query).unwrap().common), ["short"]);
        let complete = SearchQuery {
            complete_macros: true,
            ..query
        };
        assert_eq!(ids(&search(&conn, &complete).unwrap().common), ["complete"]);
    }
}
