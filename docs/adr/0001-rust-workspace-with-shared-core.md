# Rust workspace with a pure shared core crate

The server is Rust (axum + rusqlite on SQLite), serving a static SvelteKit
build as a single binary on a Mac mini reached over Tailscale. The iOS
app will be a Tauri 2 shell over the same web UI, with native plugins
for barcode scanning and a Swift WidgetKit extension for widgets.
Domain logic — portion and nutrient math, recipe derivation, trend
weight, expenditure and weekly targets — lives in a `core` crate with no
I/O, so it can later run inside the Tauri app for offline logging
without duplicating it in TypeScript.

## Implementation clarification

The original design named sqlx for the server. The implemented workspace
uses rusqlite in the shared `db` crate for both server and importers; axum
handlers run those synchronous operations with `spawn_blocking`. Using a
single SQLite binding avoids competing `libsqlite3-sys` linkage. This
clarifies the implementation without changing the original rationale for
Rust, a pure shared core, SQLite, or single-binary deployment.

## Considered Options

- **Go server** — simpler, but no code sharing with Tauri.
- **Postgres** — unnecessary for a single user; SQLite keeps backup and
  deployment to one file.
