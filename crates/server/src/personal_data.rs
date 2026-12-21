//! Shared personal-table classification, not a generic restore policy.
//! Recovery's natural keys/defaults and portable import's remapping remain
//! operation-specific. Reset retains account identity and credentials.

/// Direct ownership used identically by export filtering and recovery checks.
/// `foods` also has shared catalogue rows; dependency bundling selects those
/// separately and reset deletes only rows owned by the requested user.
pub(crate) const OWNER_TABLES: &[&str] = &[
    "preferences",
    "default_program_priors",
    "profiles",
    "weigh_ins",
    "logged_days",
    "goals",
    "targets",
    "historical_targets",
    "reference_expenditure",
    "favorite_foods",
    "hidden_search_foods",
    "recipes",
    "library_imports",
    "log_entries",
    "foods",
];

pub(crate) const FOOD_CHILDREN: &[&str] = &["food_nutrients", "portions", "barcodes"];

/// Preserve existing foreign-key order. Other personal children are removed
/// by cascades; shared catalogue rows and authentication records are retained.
pub(crate) const RESET_SQL: &[&str] = &[
    "DELETE FROM library_imports WHERE user_id=?1",
    "DELETE FROM favorite_foods WHERE user_id=?1",
    "DELETE FROM hidden_search_foods WHERE user_id=?1",
    "DELETE FROM log_entries WHERE user_id=?1",
    "DELETE FROM recipe_ingredients WHERE recipe_id IN (SELECT id FROM recipes WHERE user_id=?1)",
    "DELETE FROM recipes WHERE user_id=?1",
    "DELETE FROM targets WHERE user_id=?1",
    "DELETE FROM historical_targets WHERE user_id=?1",
    "DELETE FROM reference_expenditure WHERE user_id=?1",
    "DELETE FROM default_program_priors WHERE user_id=?1",
    "DELETE FROM goals WHERE user_id=?1",
    "DELETE FROM logged_days WHERE user_id=?1",
    "DELETE FROM weigh_ins WHERE user_id=?1",
    "DELETE FROM profiles WHERE user_id=?1",
    "DELETE FROM preferences WHERE user_id=?1",
    "DELETE FROM foods WHERE user_id=?1",
];

#[cfg(test)]
mod tests {
    use super::{FOOD_CHILDREN, OWNER_TABLES, RESET_SQL};
    use std::collections::BTreeSet;

    #[test]
    fn every_user_dependency_has_an_explicit_personal_or_instance_classification() {
        let conn = tracker_db::open_in_memory().unwrap();
        let tables: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let dependencies: Vec<(String, Vec<String>)> = tables
            .iter()
            .map(|table| {
                let parents = conn
                    .prepare(&format!("PRAGMA foreign_key_list('{table}')"))
                    .unwrap()
                    .query_map([], |row| row.get(2))
                    .unwrap()
                    .collect::<Result<_, _>>()
                    .unwrap();
                (table.clone(), parents)
            })
            .collect();
        let mut personal = BTreeSet::from(["users".to_string()]);
        loop {
            let before = personal.len();
            for (table, parents) in &dependencies {
                if parents.iter().any(|parent| personal.contains(parent)) {
                    personal.insert(table.clone());
                }
            }
            if personal.len() == before {
                break;
            }
        }
        // These instance tables are intentionally NOT personal export/restore
        // records. Identity/access survive reset. Sharing bookkeeping is lost
        // only by cascades when one of its referenced foods is reset. Tandoor
        // connections hold sealed credentials, like accounts (ADR 0012).
        // Tandoor links and pending updates are not yet portable; reset
        // removes them by cascade from the linked recipe. The bulk import
        // queue belongs to the connection and is removed on disconnect.
        let instance = [
            "users",
            "auth_accounts",
            "auth_sessions",
            "shared_food_copies",
            "tandoor_connections",
            "tandoor_links",
            "tandoor_updates",
            "tandoor_imports",
        ];
        let expected: BTreeSet<String> = OWNER_TABLES
            .iter()
            .chain(FOOD_CHILDREN)
            .copied()
            .chain(["recipe_ingredients", "log_nutrients"])
            .chain(instance)
            .map(str::to_owned)
            .collect();
        assert_eq!(
            personal, expected,
            "classify each new user-dependent table for personal export/recovery/reset or instance-only policy"
        );
        let reset_tables: BTreeSet<_> = RESET_SQL
            .iter()
            .map(|sql| sql.split_whitespace().nth(2).unwrap())
            .collect();
        for table in OWNER_TABLES {
            assert!(
                reset_tables.contains(table),
                "missing explicit reset of {table}"
            );
        }
        for table in instance {
            assert!(
                !reset_tables.contains(table),
                "instance table {table} must not be directly reset"
            );
        }
    }
}
