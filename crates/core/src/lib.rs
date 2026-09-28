//! Pure domain logic shared by the server and, later, the Tauri app.
//!
//! Nothing in this crate performs I/O. See `CONTEXT.md` for the domain
//! language and `docs/adr/0001-rust-workspace-with-shared-core.md` for
//! why this crate exists.

pub mod barcode;
pub mod expenditure;
pub mod food;
pub mod nutrients;
pub mod portions;
pub mod recipes;
pub mod targets;
pub mod trend;
pub mod units;
