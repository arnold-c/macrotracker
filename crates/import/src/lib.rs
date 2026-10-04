//! Importers for external food and history data.

pub mod catalogue;
pub mod cnf;
pub mod fdc;
pub mod macrofactor;
pub mod macrofactor_food_log;
pub mod macrofactor_library;
pub mod off;

/// Importer errors: I/O, CSV parsing or database failures.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// Helpers for the ignored real-data spike tests.
#[cfg(test)]
pub(crate) mod spike {
    use std::path::{Path, PathBuf};
    use tracker_db::foods::{self, search_foods};
    use tracker_db::rusqlite::Connection;

    pub fn data_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    /// Opens an isolated temporary database. Keep the directory alive while
    /// using the connection; never write spike output into the input data dir.
    pub fn fresh_db(name: &str) -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = tracker_db::open(&dir.path().join(name)).unwrap();
        (dir, conn)
    }

    /// Prints the top matches for each query with their portions.
    pub fn print_searches(conn: &Connection, queries: &[&str]) {
        for query in queries {
            println!("\n## {query}");
            for food in search_foods(conn, query, 6).unwrap() {
                let portions: Vec<_> = foods::portions(conn, &food.id)
                    .unwrap()
                    .into_iter()
                    .take(4)
                    .map(|p| format!("{} = {} g", p.name, p.grams))
                    .collect();
                let brand = food.brand.map(|b| format!(" ({b})")).unwrap_or_default();
                println!(
                    "- [{}] {}{brand} [{}]",
                    food.source,
                    food.name,
                    portions.join(", ")
                );
            }
        }
    }
}

/// How many foods an import added and skipped (already present).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportStats {
    pub added: usize,
    pub skipped: usize,
}
