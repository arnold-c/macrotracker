//! Search over the owner's own foods: everything they have logged,
//! favourited or created. Starting from this small set instead of the
//! catalogue-wide full-text index keeps results immediate even for
//! one-letter prefixes, so they can be shown before the catalogue search
//! finishes.

use crate::foods::{
    FoodSummary, SearchGroups, SearchQuery, has_core_macros_sql, search_category_sql,
};
use rusqlite::{Connection, Result, params};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

/// The owner's visible foods, before text matching: logged (live entries),
/// favourited, or their own custom, recipe and import foods. Owned foods
/// always use those sources, which the `(source, source_id)` index covers.
const CANDIDATES: &str = concat!(
    "WITH history AS (
       SELECT food_id, count(*) AS uses, max(eaten_at) AS last_used
       FROM log_entries WHERE user_id=?1 AND deleted_at IS NULL GROUP BY food_id
     ),
     personal(id) AS (
       SELECT id FROM foods WHERE source IN ('custom','recipe','import') AND user_id=?1
       UNION SELECT food_id FROM history
       UNION SELECT food_id FROM favorite_foods WHERE user_id=?1
     )
     SELECT f.id, f.name, f.brand, f.source, f.aliases, ",
    search_category_sql!(),
    ", COALESCE(history.uses, 0), history.last_used, favorite.food_id IS NOT NULL
     FROM personal JOIN foods f ON f.id = personal.id
     LEFT JOIN history ON history.food_id = f.id
     LEFT JOIN favorite_foods favorite ON favorite.user_id=?1 AND favorite.food_id=f.id
     WHERE f.deleted_at IS NULL AND f.library_hidden=0 AND (f.user_id IS NULL OR f.user_id=?1)
       AND NOT EXISTS (SELECT 1 FROM hidden_search_foods hidden
                       WHERE hidden.user_id=?1 AND hidden.food_id=f.id)
       AND (?2 = '' OR instr(',' || ?2 || ',', ',' || f.source || ',') > 0)
       AND (?3 = 0 OR ",
    has_core_macros_sql!(),
    ")"
);

/// Matches like the full-text search (every word prefixes a name, brand or
/// alias word) and ranks like `foods::search_groups` for the same foods.
/// Each source and group keeps its own `limit_per_group` budget; groups
/// list foods in rank order across sources.
pub fn search(conn: &Connection, search: &SearchQuery<'_>) -> Result<SearchGroups> {
    let terms: Vec<String> = words(search.input).collect();
    let Some(first) = terms.first() else {
        return Ok(SearchGroups::default());
    };
    let mut found: Vec<Candidate> = candidates(conn, search)?
        .into_iter()
        .filter(|candidate| candidate.matches(&terms))
        .collect();
    found.sort_by_cached_key(|candidate| candidate.rank(first));
    Ok(grouped(found, search.limit_per_group))
}

struct Candidate {
    food: FoodSummary,
    aliases: Option<String>,
    category: i64,
    uses: u64,
    near: u64,
    last_used: Option<String>,
    favorite: bool,
}

/// Field order is rank order, mirroring `foods::search_groups`' ORDER BY;
/// names and IDs replace full-text relevance as the final tie-breakers.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    favorite: Reverse<bool>,
    near: Reverse<u64>,
    uses: Reverse<u64>,
    last_used: Reverse<Option<String>>,
    leads: Reverse<bool>,
    not_cnf: bool,
    name_length: usize,
    name: String,
    id: String,
}

impl Candidate {
    fn matches(&self, terms: &[String]) -> bool {
        let texts = [
            Some(self.food.name.as_str()),
            self.food.brand.as_deref(),
            self.aliases.as_deref(),
        ];
        let words: Vec<String> = texts.into_iter().flatten().flat_map(words).collect();
        terms
            .iter()
            .all(|term| words.iter().any(|word| word.starts_with(term.as_str())))
    }

    fn rank(&self, first: &str) -> Rank {
        let name = fold(&self.food.name);
        Rank {
            favorite: Reverse(self.favorite),
            near: Reverse(self.near),
            uses: Reverse(self.uses),
            last_used: Reverse(self.last_used.clone()),
            leads: Reverse(leads_with(&name, first)),
            not_cnf: self.food.source != "cnf",
            name_length: self.food.name.chars().count(),
            name: self.food.name.clone(),
            id: self.food.id.clone(),
        }
    }
}

fn candidates(conn: &Connection, search: &SearchQuery<'_>) -> Result<Vec<Candidate>> {
    let near = match search.minute {
        Some(minute) => crate::diary::time_use_counts(conn, search.user_id, minute)?,
        None => BTreeMap::new(),
    };
    let sources = search.sources.join(",");
    conn.prepare_cached(CANDIDATES)?
        .query_map(
            params![search.user_id, sources, search.complete_macros],
            |row| {
                let id: String = row.get(0)?;
                Ok(Candidate {
                    near: near.get(&id).copied().unwrap_or(0),
                    food: FoodSummary {
                        id,
                        name: row.get(1)?,
                        brand: row.get(2)?,
                        source: row.get(3)?,
                    },
                    aliases: row.get(4)?,
                    category: row.get(5)?,
                    uses: row.get(6)?,
                    last_used: row.get(7)?,
                    favorite: row.get(8)?,
                })
            },
        )?
        .collect()
}

fn grouped(ranked: Vec<Candidate>, limit_per_group: usize) -> SearchGroups {
    let mut groups = SearchGroups::default();
    let mut taken = HashMap::<(String, i64), usize>::new();
    for candidate in ranked {
        let count = taken
            .entry((candidate.food.source.clone(), candidate.category))
            .or_default();
        if *count == limit_per_group {
            continue;
        }
        *count += 1;
        groups.usage.insert(
            candidate.food.id.clone(),
            (candidate.uses, candidate.near, candidate.last_used),
        );
        match candidate.category {
            0 => &mut groups.custom,
            1 => &mut groups.common,
            _ => &mut groups.branded,
        }
        .push(candidate.food);
    }
    groups
}

/// "Egg, whole" and "Egg white" lead with "egg"; "Eggplant" does not.
fn leads_with(name: &str, word: &str) -> bool {
    name.strip_prefix(word)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([',', ' ']))
}

/// Searchable words, split and folded like the full-text index's
/// `unicode61 remove_diacritics 2` tokenizer.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(fold)
}

fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(remove_diacritic)
        .collect()
}

/// Lowercase Latin letters whose canonical decomposition is a base letter
/// plus diacritics (Latin-1 Supplement and Latin Extended-A). Letters such
/// as "ø", "ł" and "æ" have no such decomposition and stay unchanged.
fn remove_diacritic(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foods::search_groups;
    use crate::test_support::memory;

    fn food(conn: &Connection, id: &str, owner: Option<&str>, source: &str, name: &str) {
        conn.execute(
            "INSERT INTO foods(id,user_id,source,name) VALUES (?1,?2,?3,?4)",
            params![id, owner, source, name],
        )
        .unwrap();
    }

    /// Toronto is UTC-5 in January: 13:00Z is 08:00 local.
    fn log(conn: &Connection, user: &str, food: &str, eaten_at: &str) {
        conn.execute(
            "INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
             VALUES (?1,?2,?3,1,100,?4,substr(?4,1,10),'America/Toronto')",
            params![format!("{user}-{food}-{eaten_at}"), user, food, eaten_at],
        )
        .unwrap();
    }

    fn complete_macros(conn: &Connection, food: &str) {
        for key in ["energy", "protein", "carbohydrate", "fat"] {
            crate::foods::set_nutrient(conn, food, key, 1.0).unwrap();
        }
    }

    fn ids(foods: &[FoodSummary]) -> Vec<&str> {
        foods.iter().map(|food| food.id.as_str()).collect()
    }

    fn all_ids(groups: &SearchGroups) -> Vec<&str> {
        let mut all: Vec<_> = [&groups.custom, &groups.common, &groups.branded]
            .into_iter()
            .flat_map(|foods| ids(foods))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn finds_only_live_visible_foods_the_owner_logged_favourited_or_created() {
        let conn = memory(&["user", "other"]);
        for (id, owner, source, name) in [
            ("logged", None, "cnf", "Banana, raw"),
            ("favourite", None, "usda", "Banana bread"),
            ("created", Some("user"), "custom", "Banana smoothie"),
            ("catalogue", None, "cnf", "Banana chips"),
            ("deleted_log", None, "cnf", "Banana cake"),
            ("others_log", None, "cnf", "Banana split"),
            ("others_food", Some("other"), "custom", "Banana muffin"),
            ("deleted", Some("user"), "custom", "Banana pudding"),
            ("library_hidden", Some("user"), "import", "Banana import"),
            ("search_hidden", None, "cnf", "Banana peppers"),
            ("unmatched", Some("user"), "custom", "Apple"),
        ] {
            food(&conn, id, owner, source, name);
        }
        for (user, id) in [
            ("user", "logged"),
            ("user", "deleted_log"),
            ("user", "search_hidden"),
            ("user", "unmatched"),
            ("other", "others_log"),
        ] {
            log(&conn, user, id, "2026-01-01T13:00:00Z");
        }
        conn.execute_batch(
            "UPDATE foods SET deleted_at='gone' WHERE id='deleted';
             UPDATE foods SET library_hidden=1 WHERE id='library_hidden';
             UPDATE log_entries SET deleted_at='gone' WHERE food_id='deleted_log';
             INSERT INTO favorite_foods(user_id,food_id) VALUES ('user','favourite');
             INSERT INTO hidden_search_foods(user_id,food_id) VALUES ('user','search_hidden');",
        )
        .unwrap();
        let found = search(&conn, &SearchQuery::new("user", "banana", 20)).unwrap();
        assert_eq!(all_ids(&found), ["created", "favourite", "logged"]);
        let theirs = search(&conn, &SearchQuery::new("other", "banana", 20)).unwrap();
        assert_eq!(all_ids(&theirs), ["others_food", "others_log"]);
    }

    #[test]
    fn matches_word_prefixes_in_names_brands_and_aliases_like_full_text_search() {
        let conn = memory(&["user"]);
        food(&conn, "brulee", Some("user"), "custom", "Crème brûlée");
        conn.execute(
            "UPDATE foods SET brand='Maison Côté', aliases='custard dessert' WHERE id='brulee'",
            [],
        )
        .unwrap();
        let counts = |input| {
            let query = SearchQuery::new("user", input, 20);
            let personal = search(&conn, &query).unwrap().custom.len();
            let full = search_groups(&conn, &query).unwrap().custom.len();
            (personal, full)
        };
        for input in [
            "creme",
            "CRÈME BRU",
            "brulee",
            "maison creme",
            "cote",
            "des",
        ] {
            assert_eq!(counts(input), (1, 1), "{input}");
        }
        for input in ["reme", "creme pie", "", " -- "] {
            assert_eq!(counts(input), (0, 0), "{input}");
        }
    }

    #[test]
    fn ranks_personal_foods_and_reports_usage_like_the_full_search() {
        let conn = memory(&["user"]);
        for (id, owner, source, name) in [
            ("favourite", None, "cnf", "Banana long name"),
            ("evening", None, "cnf", "Banana"),
            ("morning", None, "cnf", "Banana, raw"),
            ("older", None, "cnf", "Banana bread"),
            ("late", None, "cnf", "Baked banana"),
            ("created", Some("user"), "custom", "Banana smoothie"),
            ("catalogue", None, "cnf", "Banana chips"),
        ] {
            food(&conn, id, owner, source, name);
        }
        conn.execute(
            "INSERT INTO favorite_foods(user_id,food_id) VALUES ('user','favourite')",
            [],
        )
        .unwrap();
        for (id, eaten_at) in [
            ("evening", "2026-01-01T23:00:00Z"),
            ("evening", "2026-01-02T23:00:00Z"),
            ("morning", "2026-01-02T13:00:00Z"),
            ("older", "2026-01-01T13:00:00Z"),
            ("late", "2026-01-03T03:00:00Z"),
        ] {
            log(&conn, "user", id, eaten_at);
        }
        for input in ["banana", "ban", "b"] {
            for minute in [None, Some(8 * 60), Some(18 * 60), Some(22 * 60)] {
                let query = SearchQuery {
                    minute,
                    ..SearchQuery::new("user", input, 20)
                };
                let personal = search(&conn, &query).unwrap();
                let full = search_groups(&conn, &query).unwrap();
                let mine = |foods: &[FoodSummary]| -> Vec<String> {
                    foods
                        .iter()
                        .filter(|food| personal.usage.contains_key(&food.id))
                        .map(|food| food.id.clone())
                        .collect()
                };
                let context = format!("{input} at {minute:?}");
                assert_eq!(ids(&personal.common), mine(&full.common), "{context}");
                assert_eq!(ids(&personal.custom), mine(&full.custom), "{context}");
                assert_eq!(personal.common.len(), 5, "{context}");
                for (id, usage) in &personal.usage {
                    assert_eq!(usage, &full.usage[id], "{context}: {id}");
                }
            }
        }
    }

    #[test]
    fn filters_before_each_source_and_group_budget() {
        let conn = memory(&["user"]);
        for (id, owner, source, name, uses) in [
            ("incomplete", None, "cnf", "Banana", 3),
            ("cnf", None, "cnf", "Banana, raw", 2),
            ("usda", None, "usda", "Banana, ripe", 1),
            ("custom", Some("user"), "custom", "Banana smoothie", 0),
        ] {
            food(&conn, id, owner, source, name);
            for day in 1..=uses {
                log(&conn, "user", id, &format!("2026-01-0{day}T13:00:00Z"));
            }
            if id != "incomplete" {
                complete_macros(&conn, id);
            }
        }
        let query = SearchQuery::new("user", "banana", 1);
        let found = search(&conn, &query).unwrap();
        assert_eq!(ids(&found.common), ["incomplete", "usda"]);
        assert_eq!(ids(&found.custom), ["custom"]);
        let complete = SearchQuery {
            complete_macros: true,
            ..query
        };
        assert_eq!(
            ids(&search(&conn, &complete).unwrap().common),
            ["cnf", "usda"]
        );
        let custom_only = SearchQuery {
            sources: &["custom"],
            ..query
        };
        assert_eq!(all_ids(&search(&conn, &custom_only).unwrap()), ["custom"]);
    }
}
