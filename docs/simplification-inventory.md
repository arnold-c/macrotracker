# Simplification execution inventory

Snapshot after safety deletions and the initial db query/transport cleanup.
This is a navigation/audit appendix to [the execution plan](../plan-codebase-simplification.md),
not a new API contract. Paths below have the `/api/v1` prefix. No route is
approved for removal merely because it has no browser caller.

## HTTP paths and browser consumers

Browser paths are relative to `web/src/`; server modules are relative to
`crates/server/src/`. Unless another server module is named, registration
and handlers currently live in `main.rs`.

| Method / path | Browser consumer | Server owner |
| --- | --- | --- |
| GET /nutrients | routes/custom-food, lib/LibraryFoodView | food_api |
| POST /describe | routes/describe | describe |
| GET, POST /ai/keys; DELETE /ai/keys/{id}; PUT /ai/selection | routes/settings; lib/FoodSearch reads key/routing metadata | ai_key |
| PUT /ai/routing | lib/AiRouting | ai_key |
| GET, PUT /ai/logging | lib/AiLogging | ai_debug |
| GET /ai/logs (listing, viewing, download query variants) | lib/AiLogs | ai_debug |
| GET /foods/search; POST /foods/classify | lib/FoodSearch | food_api, food_classifier |
| POST /foods/serving-lookup | lib/IngredientCopy | serving_lookup |
| GET /foods/barcode/{code} | routes/foods | food_api, off |
| GET /foods/{id} | routes/foods, describe, recipe, custom-food, diary; lib/FoodSearch, IngredientCopy, LibraryFoodView, DiaryRecipeEdit | food_api |
| GET /foods/usage | lib/food-usage | food_api |
| GET /favorites; PUT, DELETE /favorites/{id} | lib/FoodSearch | food_api |
| GET, POST /diary | routes/diary, foods, describe; lib/DiaryQueue | diary |
| PATCH, DELETE /diary/{id} | routes/diary, foods (replacement) | diary |
| POST /diary/transfer | routes/diary | diary |
| GET, PUT /diary/{id}/recipe | routes/diary; lib/DiaryRecipeEdit | diary_recipes |
| GET /diary/dates; GET /diary/balance | routes/diary (calendar) | diary |
| GET /diary/macros | routes/macros | macro_reports |
| PUT, DELETE /logged-days/{date} | routes/diary | diary |
| GET, POST /weigh-ins; PUT, DELETE /weigh-ins/{id} | routes/weight, weight/new; lib/NavMenu reads measurements | weigh_ins |
| GET /weight-trend | routes/weight; lib/ProgressDashboard | reporting |
| GET /expenditure | routes/expenditure, balance; lib/ProgressDashboard | reporting |
| GET /summary/today | routes/diary; lib/ProgressDashboard | diary |
| GET /summary/{date} | **No browser caller found**; retain for external callers | diary |
| GET, PUT /profile; GET, PUT /preferences | lib/UserSettings; multiple views read preferences | user_settings |
| GET, POST /goal | routes/programs/new; lib/NavMenu reads goal | goals |
| GET /goal-prior | routes/programs/new | goals |
| GET /targets/{date} | routes/check-in; lib/NavMenu (apiOptional) | goals |
| POST /check-ins/{date} | lib/weekly-check-in, shared by route/check-in and ProgramDashboard | check_ins |
| GET /programs | lib/ProgramList, progress-summary, ProgressDashboard, TimeChart | programs |
| GET, DELETE /programs/{id}; PUT /programs/{id}/target-weight | lib/ProgramDashboard, DeleteProgram, EditProgramTarget, progress-summary | programs |
| GET, POST /recipes; GET, PUT /recipes/{id}; PUT /recipes/{id}/reference-url | routes/recipe, describe, diary; lib/LibraryFoodView. **GET /recipes has no current browser caller found** (Library uses /library) | recipes |
| POST /recipes/import-url; POST /recipes/import-photo | routes/recipe | recipe_import |
| GET, POST /custom-foods; PUT /custom-foods/{id} | routes/custom-food; lib/IngredientCopy. **GET /custom-foods has no current browser caller found** | custom_foods |
| POST /label-scan; POST /label-describe | routes/custom-food | label_scan |
| GET /library; DELETE /library/foods/{id} | lib/LibrarySection | library |
| GET, DELETE /library/staging/{id}; POST /library/staging/{id}/retry | lib/library, LibrarySection | library |
| GET /library/foods/{id}/import | routes/custom-food | library |
| GET /sharing/recipients; POST /sharing | lib/sharing, ShareItems | sharing |
| POST /import/macrofactor/preview; POST /import/macrofactor/confirm | routes/settings (direct fetch) | import |
| GET /data/export; GET /data/export/csv | routes/settings download links | import |
| POST /data/reset | routes/settings (direct fetch) | import |
| POST /data/restore/preview; POST /data/restore | routes/settings (direct fetch) | restore |
| GET /data/personal/export | routes/settings download link | restore/portable |
| POST /data/personal/preview; POST /data/personal/import | lib/PersonalDataImport | restore/portable |
| POST /auth/login, logout, password, username; GET /auth/session | lib/auth, AuthGate, AccountSettings, UsernameSettings, PasswordSettings | auth |
| GET, POST /admin/accounts; POST /admin/accounts/{id}/role, status, password, export, delete-access | lib/AdminAccounts | auth/accounts |

Keep endpoint methods, status codes and request/response contracts stable.
In particular recipe create/edit have 8,200,000-byte body limits; import and
photo limits belong to their existing route registrations. `auth::protect`
wraps the composed application; public authentication transport is distinct
from the personal request extractor. Embedded web fallback is feature-gated.

## CLI and maintenance entry points

- `tracker-import catalogue <data-dir> <database> [--allow-existing]`: CNF,
  FDC Foundation/SR Legacy/FNDDS/Branded, then Canada/US OFF CSV or gzip.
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

- `fitness-tracker-user-backup-v1`: original-owner JSON export/recovery and
  CLI backup/disaster restore. Default downloads `fitness-tracker-backup.json`;
  server export in `import.rs`, recovery in `restore.rs`.
- `fitness-tracker-personal-data-v1`: portable selective personal merge into
  the verified destination owner; default `fitness-tracker-personal-data.json`;
  `restore/portable.rs`.
- `fitness-tracker-csv-backup.zip`: CSV ZIP download; distinct from portable
  JSON and not the canonical JSON restore input.
- Whole-instance SQLite backup is a separate operational policy, documented
  in [backups](backups.md). Personal formats exclude credentials/sessions.

## Browser persistence and ownership

| Storage / key | Current owner and consumers | Semantics |
| --- | --- | --- |
| session / `diary-food-queue-v1` | lib/diary-queue; routes/foods, diary; lib/DiaryQueue | Tab-local, date-scoped uncommitted drafts |
| session / `recipe-draft` | routes/describe, recipe; lib/LibrarySection | Recipe handoff before reviewed describe |
| session / `recipe-described` | routes/describe, recipe; lib/LibrarySection | Reviewed ingredient handoff |
| session / `recipe-from-diary` | routes/diary, recipe | Selected diary draft with retained/expanded ingredient policy |
| session / `tracker-private-owner` | lib/private-owner | Owner verification and reload readiness |
| local / `food-source-preferences-v1` | lib/source-preferences | Device search source order/enabled flags |
| local / `nav-hidden` | lib/NavMenu | Presentation preference |
| local / `tracker-session-changed` | lib/auth | Cross-tab session invalidation event, not a credential |
| IndexedDB `recipe-photo-drafts` / store `photos` | lib/recipe-photo-draft (lib/photo handles conversion) | Owner-scoped photo drafts; avoid session storage quota |

Account changes clear/reload private tab state; permanent queue caches or
interchanging queue-copy and snapshot-copy semantics are not allowed.
Chart visit state is in context, **not browser storage**.

## Source-text test inventory (just-in-time conversion)

Paths are under `web/src/lib/`. This classifies intent; it does not claim
that source spelling validates the interaction. Before each component move,
extract and test its actual behavior, retaining deliberate static restrictions.

| Test file using `?raw` | Intent / treatment |
| --- | --- |
| add-menu.test.ts | Hour-only actions vs unrestricted main menu; convert behavior, retain allowed link/action restrictions |
| portion-picker.test.ts | Coarse-pointer select-all and empty-input handling; interaction behavior, not incidental handler spelling |
| food-search-display.test.ts | Default macro visibility; test state policy before restructuring |
| TimeChart.test.ts | Report/program defaults, retained visit, ticks/zero-reference draw order; behavior plus deliberate no-localStorage restriction |
| progress-chart-view.test.ts | Already tests visit retention/reset functions; layout hook spelling is incidental integration evidence |
| program-navigation.test.ts | Current/history dashboard, accessible create link, ongoing-only projection and shared chart windows; interaction/integration intent |
| weekly-check-in.test.ts | Check-in date/result policies plus both consuming views; retain function behavior coverage, replace incidental route spelling |
| ai-logs.test.ts | Admin log browsing/toggling controls and request routing; test actions, permissions and transport before moves |
| tutorials.test.ts | Help navigation and policy wording; deliberate documentation/content restrictions; whitespace incidental |
| mobile-inputs.test.ts | Touch input/viewport safety, including forbidden zoom restriction; deliberate static restriction |

The formatter exposed incidental quote/whitespace/parenthesis assertions in
seven test files. Their adjustment preserves the original assertions and is
separate from formatting; it does not fulfill later interaction-test extraction.

## Module entry points

- `crates/core/src/lib.rs`: pure model, nutrients, portions, recipes and causal
  trend; no storage/transport adapters.
- `crates/db/src/lib.rs`: schema/opening plus feature queries; schema migrations
  in `schema.rs`. Program repair remains upgrade/recovery-only.
- `crates/import/src/lib.rs`: external data adapters; `src/main.rs` owns CLI
  dispatch. `catalogue.rs` owns catalogue ordering and safety checks.
  `off.rs` owns transport-independent field normalization for CSV and HTTP;
  presentation policy preserves their distinct unnamed-serving labels.
- `crates/server/src/main.rs`: startup, current handler bulk and composition;
  existing feature route functions are in the HTTP table above.
  `reporting.rs` owns report orchestration, history, priors and targets;
  summary/balance/trend routes delegate there. Check-in/macro/program
  consumers import it explicitly. No report-date/model policy changed.
  `personal_data.rs` owns shared direct-owner/food-child classification and
  reset order; recovery natural keys and portable remapping remain separate.
  Schema coverage follows user dependencies transitively, including children
  without an owner column. `request_context.rs` requires owner extensions in
  all builds and centralizes the reporting UTC fallback. Weight-trend and\n  targets accept phone-local `today`; check-ins accept it as the default\n  calculation date when `as_of` is omitted. Explicit `as_of` wins, and\n  omitting both keeps historical week-boundary confirmation. Check-in\n  evidence stops yesterday relative to its calculation date, never UTC.
- `web/src/routes/+layout.svelte`: auth/layout, report visit context and owner
  lifecycle; route pages currently compose lib components and sometimes own
  feature logic. Request/error handling lives in `lib/api.ts`; auth refresh
  transport in `lib/auth.ts`. `lib/api.ts` also owns local-day/device-zone
  helpers; zone lookups remain dynamic. Directory moves remain pending.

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
This attempt is not a pass. Subsequent default watcher evidence is recorded
in the simplification plan's second checkpoint.

Entry points: `main.rs` owns startup/maintenance/launcher only;
`application.rs` composes feature routes, `application_tests.rs` checks
multi-feature contracts, and `web_assets.rs` preserves static/API fallback.
