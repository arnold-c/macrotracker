//! Importers for external food and history data.

pub mod cnf;
pub mod macrofactor;

/// Importer errors: I/O, CSV parsing or database failures.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// How many foods an import added and skipped (already present).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportStats {
    pub added: usize,
    pub skipped: usize,
}
