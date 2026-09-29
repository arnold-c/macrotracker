//! Importers for external food and history data.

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

    /// Opens `data/<name>`, deleting any previous copy first.
    pub fn fresh_db(name: &str) -> Connection {
        let db = data_dir().join(name);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
        }
        tracker_db::open(&db).unwrap()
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
