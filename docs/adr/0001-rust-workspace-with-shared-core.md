# Rust workspace with a pure shared core crate

The server is Rust (axum + sqlx on SQLite), serving a static SvelteKit
build as a single binary on a Mac mini reached over Tailscale. The iOS
app will be a Tauri 2 shell over the same web UI, with native plugins
for barcode scanning and a Swift WidgetKit extension for widgets.
Domain logic — portion and nutrient math, recipe derivation, trend
weight, expenditure and weekly targets — lives in a `core` crate with no
I/O, so it can later run inside the Tauri app for offline logging
without duplicating it in TypeScript.

## Considered Options

- **Go server** — simpler, but no code sharing with Tauri.
- **Postgres** — unnecessary for a single user; SQLite keeps backup and
  deployment to one file.
