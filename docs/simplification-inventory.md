# Simplification execution inventory

Current ownership map after backend/frontend simplification; initial validation
figures below are explicitly historical.
It began as an appendix to the completed simplification plan (since removed;
see the revision history) and is not a new API contract. Paths below have the `/api/v1` prefix. No route is
approved for removal merely because it has no browser caller.

## HTTP paths and browser consumers

Browser paths are relative to `web/src/`; server modules are relative to
`crates/server/src/`. Each feature registers its own routes; `application.rs` composes them.
`main.rs` is startup/maintenance/launcher, not a handler owner.

| Method / path | Browser consumer | Server owner |
| --- | --- | --- |
| GET /nutrients | routes/custom-food, lib/foods/LibraryFoodView | food_api |
| POST /describe | routes/describe | describe |
| GET, POST /ai/keys; DELETE /ai/keys/{id}; PUT /ai/selection | lib/ai/AiCredentials; lib/foods/FoodSearch has a legacy metadata probe (ordinary sessions denied) | ai_key |
| PUT /ai/routing | lib/ai/AiRouting | ai_key |
| GET, PUT /ai/logging | lib/ai/AiLogging | ai_debug |
| GET /ai/logs (listing, viewing, download query variants) | lib/ai/AiLogs | ai_debug |
| GET /foods/search; POST /foods/classify | lib/foods/FoodSearch | food_api, food_classifier |
| POST /foods/serving-lookup | lib/recipes/IngredientCopy | serving_lookup |
| GET /foods/barcode/{code} | routes/foods | food_api, off |
| GET /foods/{id} | routes/foods, describe, recipe, custom-food, diary; lib/foods/food-detail (all listed routes); lib/recipes/{IngredientCopy,DiaryRecipeEdit}, lib/foods/{FoodSearch,LibraryFoodView} | food_api |
| GET /foods/usage | lib/foods/food-usage | food_api |
| GET /favorites; PUT, DELETE /favorites/{id} | lib/foods/FoodSearch | food_api |
| GET, POST /diary | routes/diary, foods, describe; lib/diary/DiaryQueue | diary |
| PATCH, DELETE /diary/{id} | routes/diary, foods (replacement) | diary |
| POST /diary/transfer | routes/diary | diary |
| GET, PUT /diary/{id}/recipe | routes/diary; lib/recipes/DiaryRecipeEdit | diary_recipes |
| GET /diary/dates; GET /diary/balance | routes/diary (calendar) | diary |
| GET /diary/macros | routes/macros | macro_reports |
| PUT, DELETE /logged-days/{date} | routes/diary | diary |
| GET, POST /weigh-ins; PUT, DELETE /weigh-ins/{id} | routes/weight, weight/new; lib/ui/NavMenu reads measurements | weigh_ins |
| GET /weight-trend | routes/weight; lib/progress/ProgressDashboard | reporting |
| GET /expenditure | routes/expenditure, balance; lib/progress/ProgressDashboard | reporting |
| GET /summary/today | routes/diary; lib/progress/ProgressDashboard | diary |
| GET /summary/{date} | **No browser caller found**; retain for external callers | diary |
| GET, PUT /profile; GET, PUT /preferences | lib/accounts/UserSettings; multiple views read preferences | user_settings |
| GET, POST /goal | routes/programs/new; lib/ui/NavMenu reads goal | goals |
| GET /goal-prior | routes/programs/new | goals |
| GET /targets/{date} | routes/check-in; lib/ui/NavMenu (apiOptional) | goals |
| POST /check-ins/{date} | lib/progress/weekly-check-in, shared by route/check-in and ProgramDashboard | check_ins |
| GET /programs | lib/progress/ProgramList, progress-summary, ProgressDashboard; report pages own spans passed to TimeChart | programs |
| GET, DELETE /programs/{id}; PUT /programs/{id}/target-weight | lib/progress/ProgramDashboard, DeleteProgram, EditProgramTarget, progress-summary | programs |
| GET, POST /recipes; GET, PUT /recipes/{id}; PUT /recipes/{id}/reference-url | routes/recipe, describe, diary; lib/foods/LibraryFoodView. **GET /recipes has no current browser caller found** (Library uses /library) | recipes |
| POST /recipes/import-url; POST /recipes/import-photo | routes/recipe | recipe_import |
| GET, POST /custom-foods; PUT /custom-foods/{id} | routes/custom-food; lib/recipes/IngredientCopy. **GET /custom-foods has no current browser caller found** | custom_foods |
| POST /label-scan; POST /label-describe | routes/custom-food | label_scan |
| GET /library; DELETE /library/foods/{id} | lib/foods/LibrarySection | library |
| GET, DELETE /library/staging/{id}; POST /library/staging/{id}/retry | lib/foods/library, LibrarySection | library |
| GET /library/foods/{id}/import | routes/custom-food | library |
| GET /sharing/recipients; POST /sharing | lib/foods/sharing, ShareItems | sharing |
| POST /import/macrofactor/preview; POST /import/macrofactor/confirm | lib/data-transfer/MacroFactorImport (api/FormData) | import |
| GET /data/export; GET /data/export/csv | lib/data-transfer/ExportData download links | personal_export |
| POST /data/reset | lib/data-transfer/ResetData (api) | personal_export |
| POST /admin/accounts/{id}/restore/preview; POST /admin/accounts/{id}/restore | lib/data-transfer/RecoveryImport (administrator target/password) | auth/accounts + restore transaction engine |
| POST /data/restore/preview; POST /data/restore | lib/data-transfer/RecoveryImport (api) | restore |
| GET /data/personal/export | lib/data-transfer/ExportData download link | restore/portable |
| POST /data/personal/preview; POST /data/personal/import | lib/data-transfer/PersonalDataImport | restore/portable |
| POST /auth/login, logout, password, username; GET /auth/session | lib/accounts/auth, AuthGate, AccountSettings, UsernameSettings, PasswordSettings | auth |
| GET, POST /admin/accounts; POST /admin/accounts/{id}/role, status, password, export, delete-access | lib/accounts/AdminAccounts | auth/accounts |

Keep endpoint methods, status codes and request/response contracts stable
except the approved additive phone-local today parameters and owner-scoped
workbook ID confirmation contract documented in the linked policies.
In particular recipe create/edit have 8,200,000-byte body limits; import and
photo limits belong to their existing route registrations. `auth::protect`
wraps the composed application; public authentication transport is distinct
from the personal request extractor. Embedded web fallback is feature-gated.

## CLI and maintenance entry points

- `tracker-import catalogue [<data-dir>] <database> [--allow-existing]
  [--cnf DIR] [--fdc-foundation|--fdc-sr-legacy|--fdc-fndds|--fdc-branded DIR]
  [--off FILE]`: CNF, FDC Foundation/SR Legacy/FNDDS/Branded, then Canada/US
  OFF CSV or gzip, each only if downloaded (missing ones are reported and
  skipped). Path options win over the data-directory layout and must exist.
  Never deletes files; conservatively refuses any owner row without opt-in.
- `tracker-import macrofactor <export.xlsx> <database> <user-id>`.
- `tracker-import macrofactor-food-log <export.csv> <database> <user-id> <IANA-zone>`.
- Server normal launch and `--with-pass-cli` launcher: `main.rs`.
- `recover-admin --database PATH --user-id ID`: host-local recovery.
- `backup --database PATH --user-id ID --output-dir DIR`.
- `backup-cron` with the same ownership/output options, `--time HH:MM`,
  `--frequency daily|weekly`, and weekly `--weekday 0-6`: prints cron text;
  does not install a schedule. Host-local time, not phone time.
- `restore-backup --database NEW_PATH --input BACKUP.json`: fresh-database
  restore; not personal merge/import. These four commands live in
  `maintenance.rs`. Do not rehearse against production data or schedules.
- Ignored catalogue spikes are exploratory tests, not a production import
  interface. Output databases are temporary. Other ignored real-export or
  live-provider spikes remain excluded from automated validation.

## Export format names and boundaries

- `macro-tracker-user-backup-v1`: original-owner JSON export/recovery and
  CLI backup/disaster restore. Default downloads `macro-tracker-backup.json`;
  server export in `personal_export.rs`, recovery in `restore.rs`.
- `macro-tracker-personal-data-v1`: portable selective personal merge into
  the verified destination owner; default `macro-tracker-personal-data.json`;
  `restore/portable.rs`.
- `macro-tracker-csv-backup.zip`: CSV ZIP download; distinct from portable
  JSON and not the canonical JSON restore input.
- Pre-rename `fitness-tracker-*-v1` tags remain accepted on import.
- Whole-instance SQLite backup is a separate operational policy, documented
  in [backups](backups.md). Personal formats exclude credentials/sessions.

## Browser persistence and ownership

| Storage / key | Current owner and consumers | Semantics |
| --- | --- | --- |
| session / `diary-food-queue-v1` | lib/diary/diary-queue; routes/foods, diary; lib/diary/DiaryQueue | Tab-local, date-scoped uncommitted drafts |
| session / `recipe-draft` | lib/recipes/recipe-handoff; describe/recipe/Library callers | Recipe handoff before reviewed describe |
| session / `recipe-described` | lib/recipes/recipe-handoff; describe/recipe/Library callers | Reviewed ingredient handoff |
| session / `recipe-from-diary` | lib/recipes/recipe-handoff; diary/recipe callers | Selected diary draft with retained/expanded ingredient policy |
| session / `tracker-private-owner` | lib/accounts/private-owner | Owner verification and reload readiness |
| local / `food-source-preferences-v1` | lib/foods/source-preferences | Device search source order/enabled flags |
| local / `nav-hidden` | lib/ui/NavMenu | Presentation preference |
| local / `tracker-session-changed` | lib/accounts/auth | Cross-tab session invalidation event, not a credential |
| IndexedDB `recipe-photo-drafts` / store `photos` | lib/recipes/recipe-photo-draft (lib/ui/photo handles conversion) | Owner-scoped photo drafts; avoid session storage quota |

Account changes clear/reload private tab state; permanent queue caches or
interchanging queue-copy and snapshot-copy semantics are not allowed.
Chart visit state is in context, **not browser storage**.

## Source-text test inventory (just-in-time conversion)

Paths are under `web/src/lib/`. This classifies intent; it does not claim
that source spelling validates the interaction. Before each component move,
extract and test its actual behavior, retaining deliberate static restrictions.

| Test file using `?raw` | Intent / treatment |
| --- | --- |
| ui/add-menu.test.ts | Hour-only actions vs unrestricted main menu; convert behavior, retain allowed link/action restrictions |
| foods/portion-picker.test.ts | Coarse-pointer select-all and empty-input handling; interaction behavior, not incidental handler spelling |
| foods/food-search-display.test.ts | Default macro visibility; test state policy before restructuring |
| progress/charts/TimeChart.test.ts | Defaults/visit/gesture behavior is in chart-interaction tests; retain deliberate ticks/zero draw-order and no-routing/no-fetch/no-storage restrictions |
| progress/progress-chart-view.test.ts | Already tests visit retention/reset functions; layout hook spelling is incidental integration evidence |
| progress/program-navigation.test.ts | Current/history dashboard, accessible create link, ongoing-only projection and shared chart windows; interaction/integration intent |
| progress/weekly-check-in.test.ts | Check-in date/result policies plus both consuming views; retain function behavior coverage, replace incidental route spelling |
| ai/ai-logs.test.ts | Admin log browsing/toggling controls and request routing; test actions, permissions and transport before moves |
| ui/tutorials.test.ts | Help navigation and policy wording; deliberate documentation/content restrictions; whitespace incidental |
| ui/mobile-inputs.test.ts | Touch input/viewport safety, including forbidden zoom restriction; deliberate static restriction |

The formatter exposed incidental quote/whitespace/parenthesis assertions in
seven test files. Their adjustment preserves the original assertions and is
separate from formatting; it does not fulfill later interaction-test extraction.

## Module entry points

- `crates/core/src/lib.rs`: pure model, nutrients, portions, recipes and causal
  trend; no storage/transport adapters.
- `crates/db/src/lib.rs`: schema/opening plus feature queries; schema migrations
  in `schema.rs`. Program repair remains upgrade/recovery-only.
- `crates/import/src/lib.rs`: external data adapters; `src/main.rs` owns CLI
  dispatch. `catalogue.rs` owns catalogue order, locations and safety checks.
  `off.rs` owns transport-independent field normalization for CSV and HTTP;
  presentation policy preserves their distinct unnamed-serving labels.
- `crates/server/src/main.rs`: startup/maintenance/launcher and declarations;
  `application.rs` composes feature routes with verified-session protection.
  `request_context.rs` separates user-free router state from verified Owner;
  fixtures inject explicit owners, with no extractor fallback.
- `reporting.rs` and `reporting/{intake,trend}.rs`: request-local evidence,
  timelines, histories, priors, targets and explicit intake/fallback policies.
  Core owns numeric inference; db owns SQL. See [report date policy](report-date-policy.md).
- `personal_data.rs`: schema classification and explicit reset order.
  `personal_export.rs`: snapshots/CSV/reset; recovery and portable import keep
  distinct identities and compatibility policies. See [format inventory](personal-format-inventory.md).
- `import.rs`: reviewed MacroFactor ingestion; `import_staging.rs` retains
  bounded owner-scoped workbook uploads. CLI/web share borrowed readers and
  category ordering; see [import review](macrofactor-import.md).
- `web/src/routes/+layout.svelte`: auth/layout and report-visit context.
  `lib/accounts/` owns authentication/private-owner cleanup; `lib/api.ts`
  owns ordinary requests, auth-required notification, dynamic date/zone helpers.
  Only api.ts and accounts/auth.ts call fetch.
- `web/src/lib/{diary,foods,recipes,progress,accounts,ai,data-transfer,ui}/`:
  feature implementations and colocated tests. `foods/food-detail.ts` owns
  detail transport, request ownership, explicit mass policies and editor-local
  concurrent reuse; `recipes/recipe-handoff.ts` owns all recipe session keys.
  `recipes/ingredient-copy.svelte.ts` owns component-local retry identity,
  not settled detail data. Photos stay owner-verified in IndexedDB.
- `settings/+page.svelte` selects feature views. AI metadata loads only in
  the mounted administrator AI view, not unrelated settings. MacroFactor,
  recovery, export and reset own their separate state/confirmation policies.
- `progress/charts/chart-interaction.svelte.ts` owns chart interaction state;
  math modules retain meaningful axis/line/window/tooltip interfaces. TimeChart
  renders SVG and adapts DOM geometry/capture/resize/keyboard events; report
  pages own program loading and report visits/defaults.

## Validation evidence

The backend watcher has run core, db, importer library/CLI, server and doc
unit suites; its logs do not show embedded-web tests. The frontend watcher
runs Vitest, Svelte sync/check, and production build (all visible in its log).
Exact watcher launch commands are not printed by these logs; do not invent
flags, assume embedded-web coverage, or count ignored tests as passes.
Latest passing initial gates: backend `20261002T202003Z-11763`; frontend
`20261002T204751Z-23762` after formatting/assertion maintenance. Future gates
must have starts after their own final relevant edits. Embedded-web validation
and real-device/browser checks remain open. After the formatter sandbox
update, targeted embedded validation was attempted with
`cargo test -p tracker-server --features web serves_embedded_web_and_rejects_unknown_api_paths`;
cold Linux compilation timed out after 600 seconds without running tests.
This attempt is not a pass. Subsequent default watcher evidence was recorded
in the (removed) simplification plan's second checkpoint.

Entry points: `main.rs` owns startup/maintenance/launcher only;
`application.rs` composes feature routes, `application_tests.rs` checks
multi-feature contracts, and `web_assets.rs` preserves static/API fallback.

## Current tooling and acceptance checkpoint

JavaScript manifest/lock ownership is exclusively `web/package.json` and
`web/yarn.lock`; the package pins Yarn 4.18.1. Cargo's feature-gated build
starts Corepack in web/, so a package-less root cannot select global Yarn 1.
It watches frontend source, package/lock, web Yarn configuration and build
configuration; formatter-only .prettierrc is not a build input. Plain Rust
tests still need no Node.

The root .yarnrc.yml is present in the user's existing sandbox revision
`1d29cf72`; it is platform configuration, not a JavaScript package. Leave it
unchanged rather than deleting pre-existing user configuration. Root .yarn/ contains
only ignored install-state metadata; root node_modules and root manifests/
locks are absent. No cleanup/dependency reinstall was performed.

Frontend watcher `20261003T074526Z-6929`: 431 tests, zero diagnostics,
static build. Backend `20261003T065634Z-81697` passes default suites including
204 server tests (upstream proc-macro-error2 future-compatibility warning).
These runs start after the final relevant source edits; later edits are docs.
Exact watcher launch commands remain unavailable; do not infer feature flags.
Embedded-web sandbox compilation timed out/shared-target I/O failed; using
`--target-dir /tmp/tracker-embedded-web -j 2` completed dependency compilation
but web build is blocked by missing `@rollup/rollup-linux-arm64-gnu`.
No embedded test ran. A web-local relink/install requires approval; native
watcher success is not a Linux optional-dependency or embedded-route pass.

Real-browser/device, live-provider, scheduler and clean-install acceptance
remain unconfirmed. Optional diary gesture restructuring is deferred until
phone testing is available, as required by Phase 13.
