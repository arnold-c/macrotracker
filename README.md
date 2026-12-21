# Macro Tracker

A self-hosted food, weight and expenditure tracker, built as a private
replacement for MacroFactor. Log food by search, barcode, AI description
or recipe. Log daily weigh-ins to get a trend weight and an estimated
expenditure, and get weekly calorie and macro targets from a check-in.
Everything runs on your own computer: one Rust program and one SQLite
file, reached over a private network such as Tailscale.

- **Food logging:** timestamped entries, named portions ("1 medium
  banana"), barcode and Nutrition Facts label scanning, AI describe
  (bring your own OpenAI, Anthropic, Gemini or OpenRouter key), recipes
  from ingredients, links or cookbook photos.
- **Food data:** local copies of the Canadian Nutrient File, USDA
  FoodData Central and Open Food Facts, with live Open Food Facts lookups
  for barcodes it doesn't have.
- **Progress:** trend weight, expenditure with uncertainty bands,
  calorie balance and macro charts, programs with goals and weekly
  check-ins.
- **Accounts:** several password accounts with their own diaries, food
  sharing between them, JSON backups, MacroFactor history import.
- **Apps:** an installable web app, plus macOS and Android apps that
  connect to your server; Android adds a native barcode scanner.

The expenditure model works but is not yet calibrated; see `plan.md`.

## Install

The **[install guide](site/public/install.html)** and
**[hosting guide](site/public/hosting.html)** walk through everything.
They're also published as the guide site (`site/`). In short:

1. **Server**, on an always-on Mac or Linux machine:

   ```sh
   brew install arnold-c/tap/macro-tracker-server
   ```

   Or download `macro-tracker-server-<version>-<platform>.tar.gz` from
   the [releases](https://github.com/arnold-c/macrotracker/releases)
   (macOS arm64/x64, Linux x64/arm64), or build from source. Then load
   the food databases with `tracker-import`, set `TRACKER_AUTH_ORIGIN`
   and the first administrator in `server.env`, and start it
   (`brew services start macro-tracker-server`).
2. **HTTPS on a private network**, for example
   `tailscale serve --bg 3000`.
3. **Devices:** open the address in a browser and add it to the home
   screen, or install an app and connect it to your server (scan the QR
   code in **Settings → App**):
   - macOS: `brew install --cask arnold-c/tap/macro-tracker` (not
     notarized: allow it once with **Open Anyway**);
   - Android: add `https://github.com/arnold-c/macrotracker` in
     [Obtainium](https://github.com/ImranR98/Obtainium).

## Documentation

| Topic | Where |
| --- | --- |
| Requirements, architecture, milestones | `plan.md` |
| Domain glossary | `CONTEXT.md` |
| Decisions | `docs/adr/` |
| Accounts and sign-in settings | `docs/authentication.md` |
| Backups and disaster recovery | `docs/backups.md` |
| Releases, Homebrew tap and release workflow | `docs/releases.md` |
| macOS and Android apps | `docs/tauri-app.md`, `plan-tauri.md` |
| Food sharing, personal data, imports, Tandoor | `docs/sharing.md`, `docs/personal-data.md`, `docs/macrofactor-import.md`, `docs/tandoor.md` |
| Guide site | `site/README.md` |

## Development

Requires Rust 1.85 or newer and Node.js 20 or newer with Corepack.

```sh
(cd web && corepack yarn install)   # once, and when web/yarn.lock changes
cargo test                          # Rust tests; no Node or UI build needed
(cd web && corepack yarn test)      # web tests, type check and build
cargo run-dev                       # builds the UI, embeds it and serves it
```

`cargo run-dev` reads its settings through `pass-cli run --env-file
.env/server.env`; to run without Proton Pass CLI, load the file yourself
and run `cargo run -p tracker-server --features web`. `just --list`
shows the recipes for the apps, releases and guide site.

```
crates/core/     pure domain: units, nutrients, portions, recipes, trend
                 weight, expenditure, targets
crates/db/       SQLite schema, migrations and queries
crates/server/   axum HTTP API, AI adapters, maintenance commands; serves
                 the embedded web app
crates/import/   tracker-import: food catalogues and MacroFactor history
web/             SvelteKit web app
apps/tauri/      Tauri shell for macOS and Android
packaging/       Homebrew cask and formula templates
site/            public guide website
```

## License

MIT.
