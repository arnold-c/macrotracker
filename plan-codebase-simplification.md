# Codebase simplification plan

Status: implementation checkpoints through Phase 12 are recorded below;
old review snapshots describe the starting point, not the current layout.
Feature directories, shared food/draft owners, Settings/Admin views and chart
interaction ownership are implemented with recorded automated gates.
Phase 13 is optional and deferred until real-phone testing is available.
Phase 14 documentation/tooling reconciliation is recorded below; clean
installation still requires approval. Phase 15 acceptance remains open,
including embedded web, browser/device and operational validation. Exact
watcher launch commands remain unconfirmed. Per-phase checkboxes/evidence,
not this summary, determine completion.
Initial Rust formatting (`mrqoytqk`, "fmt: all rust files") remains the
validated baseline; no repeat formatting revision is required.

Purpose: make the codebase as simple and understandable as possible by
removing duplicated implementation and repeated computation, concentrating
domain knowledge and state ownership, and making the repository easy to
navigate, without losing existing functionality. This supplements `plan.md`;
its domain requirements and `CONTEXT.md` remain authoritative. Read the
relevant `docs/adr/` decisions before each phase.

## How to read this plan

Each phase states its **end state**, the **concrete deletions** it should
produce, the **tests** that protect it, and **measurable acceptance**. The
non-negotiable invariants are stated once below and apply to every phase;
phases do not restate them. Line references describe the reviewed starting
point; re-check current files before each phase.

## Agreed scope and decisions

- Keep the existing Rust workspace: `core`, `db`, `server`, and `import`.
  Do not add crates, a generic repository framework, or a new application
  architecture merely to reorganize existing code.
- Keep SvelteKit routes and external HTTP paths stable during structural work.
  Additive request parameters/endpoints are allowed when documented; removing
  an endpoint requires an audit and explicit user approval.
- Front-load low-risk, high-value work: safety fixes and deletions, backend
  handler foundations, then reporting consolidation, before frontend moves.
  Frontend test rewrites happen just in time, not as an up-front phase.
- Remove the legacy trend comparison without creating a replacement.
  `compare_trend` compares the old interpolated EWMA, not the application's
  model trend. `compare_expenditure` uses the current filter but compares
  expenditure, not tissue weight. The user no longer needs the trend
  comparison. Keep causal fallback and model correctness tests; do not tune
  the model as part of this cleanup.
- Preserve removed root `package.json`, `package-lock.json` and `yarn.lock`.
  JavaScript dependency ownership belongs in `web/`; do not recreate a root
  package. The original review also recorded root .yarnrc.yml deletion, but
  the current tracked file is present in the user's sandbox revision
  `1d29cf72`. It is left unchanged; no root-config cleanup is assumed approved.
  Root .yarn/ is ignored install-state metadata, not another package.
- Correct stale documentation, but distinguish original decision history from
  misleading descriptions of the current implementation.
- A smaller file count is not the objective. A module earns its place when its
  interface hides meaningful behavior. Do not replace duplication with
  pass-through modules, and merge existing modules that are only a few lines
  with no independent purpose.
- Do not generate TypeScript types from Rust (ts-rs, specta, etc.) in this
  work; the build complexity outweighs the gain at this size. Revisit later.

## Non-negotiable invariants

Every phase must preserve these unless a separate behavioral change is
explicitly agreed and tested:

1. Nutrient profiles use the canonical per-100 g basis. Unknown nutrients are
   not zero; recipe fibre/sugars have their documented special handling.
2. Diary timestamps, recorded local dates/time zones, and nutrient snapshots
   retain their meanings. Editing a food changes history only through the
   existing explicit recalculation choice.
3. Ownership comes from verified sessions. Bootstrap owner configuration is
   not a request identity. Ordinary users cannot manage instance AI credentials,
   accounts, recovery, or diagnostic payload logs.
4. Programs remain canonical, non-overlapping chronological intervals with
   frozen priors and program/week-scoped saved targets. New programs do not
   rewrite earlier inference. Legacy repair stays confined to upgrade/recovery.
5. Manual logging restores time-aware last-used quantities. Describe preserves
   stated amounts. Saved recipe editing preserves ingredient masses. One-time
   recipe edits use the logged serving and immutable hidden variants.
6. Exported workbook recipe nutrition remains authoritative until the explicit
   switch to ingredient-calculated nutrition. Provenance remains independent
   of editable ingredient amounts.
7. AI parsing, classification, web lookup, and fallback retain their distinct
   capabilities, confirmation rules, diagnostics, cost/retry limits, and owner
   attribution. Batch reconstruction remains the documented exception.
8. Diary queues are tab-local and date-scoped. Successful logs leave the queue;
   failed/uncommitted drafts remain. Queued copies and immediate snapshot copies
   are not interchangeable.
9. Personal import, original-owner recovery, direct sharing, and whole-instance
   backup retain separate policies. Credentials and sessions never enter
   personal JSON exports.
10. Touch, keyboard, reduced-motion, accessibility, and account-switch cleanup
    behavior remain intact.
11. JSON response shapes are unchanged by structural revisions. Where a server
    transport type is removed in favour of serializing a db type, the emitted
    JSON must be byte-for-byte equivalent and covered by a response test.

Do not touch production databases, personal exports, `.env/`, credentials,
Caddy, backup schedules, or live AI providers for this work. Use isolated
synthetic fixtures, temporary directories, and local provider mocks.

## Review findings and where they are resolved

Original review findings:

| Finding | Phase |
| --- | --- |
| R1. Reduce responsibilities in server `main.rs` | 2, 3, 4 |
| R2. Consolidate reporting/inference/targets | 3 |
| R3. Remove MacroFactor CSV round-trip | 7 |
| R4. Share OFF normalization | 6 |
| R5. Separate Settings and Administration | 11 |
| R6. Consolidate reviewed food selection and recipe drafts | 10 |
| R7. Feature-oriented frontend directories | 9 |
| R8. Concentrate chart/diary interaction state | 12, 13 |
| R9. Centralize personal-data format/table knowledge | 8 |
| R10. Replace implementation-text tests | Just-in-time rule; 9–13 |
| Smaller: compatibility-wrapper chains | 5 |
| Smaller: legacy trend comparison | 1 |
| Smaller: stale documentation | Inline updates; 14 |
| Smaller: root/web JavaScript tooling ownership | 0, 14 |

Additional findings from the second review:

| Finding | Phase |
| --- | --- |
| N1. Report history recomputed per day and per request (`diary_balance` runs a full inference per day; Progress page and every `TimeChart` refetch `/programs`) | 3, 12 |
| N2. Inconsistent "today": some endpoints use the phone date, others silently use the server's UTC date | 3 (characterize, then behavioral fix) |
| N3. Two unnamed daily-intake policies and a dead branch in `expenditure_history_at` | 1 (dead branch), 3 (policies) |
| N4. Causal fallback written 3×, same-day weight averaging 3×, EWMA `0.1` repeated | 1, 3 |
| N5. Handler boilerplate: owner clone, date parsing, `found → 204/404`, `today` defaulting, duplicated validation | 2 |
| N6. Server transport types that mirror db types field for field | 2 |
| N7. Wrapper chains across search, recipes, goals, check-ins, diary, summary, AI | 5 |
| N8. SQL split across crates (server `library.rs` job state machine; inline SQL in handlers and reporting) | 2, 3, 4 |
| N9. MacroFactor workbook round-tripped through the browser as `number[]`, written to temp files repeatedly, and import order duplicated between CLI and web | 7, 11 |
| N10. Ignored catalogue spike test deletes `data/spike.sqlite`, the default development database | 1 |
| N11. Formatting never scheduled | 0 (Rust and frontend done) |
| N12. Bootstrap/session owner distinction enforced only by convention | 2 |
| N13. Frontend: repeated JSON request boilerplate, repeated time-zone lookup, duplicated wire types, very small single-function modules, OFF nutrient set differs between adapters | 6, 9 |

## Execution and validation rules

- Begin each phase with `jj status` and a check of the current files.
- Keep moves, behavior-preserving consolidation, and intentional behavior changes
  in separate small revisions. Never combine formatting with moves.
- Use `component: brief summary` revision titles. Explain purpose and whether
  the change is structural or behavioral in the body; wrap at 72 columns.
- Prefer explicit imports. Avoid wildcard parent imports, barrel re-export
  chains, generic `utils/` dumping grounds, and interfaces for hypothetical
  adapters. Remove temporary bridges before a phase ends.
- If a behavioral discrepancy appears, characterize it with a test first and
  record it in this plan rather than silently choosing a side.
- Update test import paths and the architecture map when files move. Update
  behavior documentation in the same revision as any approved behavior change.

### Just-in-time test conversion

Do not rewrite all source-text (`?raw`) tests up front. Before moving or
restructuring a module, convert only the tests that would obstruct that move:

- Classify each assertion as behavior, deliberate static restriction (e.g. a
  forbidden viewport setting), or incidental spelling. Keep the first two.
- Prefer extracting component state into a `.svelte.ts` module (Svelte 5 runes)
  or a pure TypeScript function and testing that without a DOM.
- Add a DOM-capable Vitest environment only when an interaction genuinely
  cannot be tested otherwise; review the dependency before installing and do
  not introduce a second test framework.
- Interaction coverage must not be replaced solely with static markup checks.

### Test gates

`.pi/test-watch/` exists with `backend` and `frontend` suites. For covered
changes, use the suite's `status` file instead of launching duplicate runs.
After the final edit for a gate, require a completed successful run whose
`started_at` is later than that edit. A missing, running, or stale result is
not a pass; a later `finished_at` alone is insufficient. Read the named log on
failure.

If a watcher does not cover a relevant test/configuration, run it explicitly:

- Rust: targeted `cargo test -p tracker-core`, `-p tracker-db`,
  `-p tracker-import`, or `-p tracker-server`, with filters where helpful.
- Web: from `web/`, targeted Vitest tests during development; the complete
  `yarn test` gate includes Vitest, Svelte checks, and a production build.
- Embedded frontend routes: `cargo test -p tracker-server --features web` when
  not covered by the backend watcher. Confirm watcher commands in their logs.
- Never run ignored tests that touch `data/` (see Phase 1) and never treat
  ignored tests or live-browser checks as automated passes. List manual checks
  separately.

Documentation-only revisions need content/link review, not a runtime suite.

### Query-count instrumentation

Phases 3 and 4 assert query counts rather than wall-clock time. Use
`rusqlite`'s trace/profile hook (or a counting wrapper in test code only) to
count statements per request in synthetic fixtures. Do not add production
instrumentation for this.

## Phase 0 — Baseline and tooling decisions

Preparation; no behavioral changes.

Done:

- [x] One-off `cargo fmt` across all Rust files (`mrqoytqk`). Backend watcher
      passed on a run started after it.

Remaining:

- [x] Preserve the user's root manifest/lockfile deletions; record any other
      in-flight work.
- [ ] Record current watcher results and commands as the baseline.
      Results and observable suite coverage are recorded, but exact launch
      commands are not printed in available logs. Embedded-web coverage
      remains unconfirmed and is not claimed.
- [x] Decide the single frontend formatter: either declare `prettier` and
      `prettier-plugin-svelte` in `web/package.json` and move `.prettierrc`
      into `web/` (or point to it explicitly), or remove `.prettierrc`. Today
      `TimeChart.svelte` is Prettier-formatted (double quotes) while other Svelte
      files are not. Dependency installation needs approval.
- [x] If a formatter is adopted, apply it in one formatting-only revision
      before any frontend file moves.
- [x] Inventory: public HTTP routes and which frontend code calls each;
      CLI/maintenance commands; backup format names; session/local storage
      keys; module entry points. Flag endpoints with no caller for later
      review (e.g. `GET /api/v1/summary/{date}` has no frontend caller).
      Do not remove any endpoint without user approval.
- [x] Inventory `?raw` tests and what each intends to protect, for use by
      the just-in-time rule.

Inventory appendix: [HTTP, commands, formats, storage and test intent](docs/simplification-inventory.md).
The appendix flags uncoupled list endpoints as well as the date-summary
endpoint; none is removed. Frontend watcher passed after formatting and
incidental assertion maintenance (`20261002T204751Z-23762`). The updated
sandbox now provides rustfmt; subsequent Rust revisions use `cargo fmt --all`.

Acceptance: baseline recorded; one frontend formatting invocation is
documented and works from `web/`; endpoint inventory exists in this plan or
an appendix.

## Execution record

- Initial working copy: clean (`txvxtvrz`, parent `ytwzwmlp`); no in-flight
  edits. Root JS manifest/lockfiles remain absent.
- Baseline backend: successful run started 2026-10-02T19:14:13Z,
  finished 19:14:34Z (`backend-20261002T191413Z-26929.log`).
- Baseline frontend: successful run started 2026-10-02T19:03:57Z,
  finished 19:04:14Z (`frontend-20261002T190357Z-21650.log`).
- Initial Rust formatting attempt was blocked because `cargo-fmt` was
  absent. The user updated the sandbox; `cargo fmt --all` now succeeds.
  Tool installation is outside the current restricted-exec allowlist.
- Phase 0 formatter: Prettier and prettier-plugin-svelte are declared only
  in `web/package.json`. `corepack yarn --cwd web format` explicitly uses
  the existing root `.prettierrc` and formats source/config inputs only,
  not generated build output. Formatting-only application is separate
  (`oszvtlmv`). Seven formatting-sensitive test assertions are adjusted in
  a following test-only revision: collapse irrelevant whitespace, accept
  redundant parentheses and preserve quote-independent prohibitions.
  These are incidental spelling fixes, not a substitute for the behavioral
  conversions required before later component restructuring.
- The sandbox initially selected Yarn 1 at the package-less root, and its
  timed-out linking left missing Lucide files. Sandbox-local Yarn config
  now delegates to the cached Yarn 4.18.1; an immutable reinstall with
  invalidated local link metadata restored those files. Web-local Yarn
  supported architectures retain macOS and Linux native dependencies for
  the mounted checkout (host watchers plus sandbox). No root package was
  created. Frontend watcher failures during repair are not passes.
- Manual frontend validation during repair also lacked a device time zone
  in this container. The watcher passed that test; do not change application
  behavior based on this environment discrepancy. Subsequent covered
  validation uses watcher logs per the user's instruction. Manual tests are
  allowed only when watchers do not appear to update (including after installs).

### First completed-revision checkpoint

| Revision | Resolution | Evidence |
| --- | --- | --- |
| `txvxtvrz` | 1A catalogue command and isolated spikes | Backend `20261002T200830Z-4162` |
| `llpkwkty` | 1B legacy trend deletion and causal tests | Backend `20261002T201104Z-5510` |
| `ysqmwyyr` | 1C unreachable empty intake deletion | Backend `20261002T201257Z-6543` |
| `yxuywkkn` | 2D food, diary-date and import existence SQL | Backend `20261002T201646Z-8787` |
| `xoqvmppl` | 2C remove matching transport copies | Characterization `20261002T201836Z-9918`, backend `20261002T202003Z-11763` |
| `lmsmkmtv` | 0 formatter dependencies/script and mounted native deps | Frontend `20261002T203813Z-19060` |
| `oszvtlmv` | 0 formatting-only source pass | Combined gate with following test maintenance |
| `rytpnupy` | Incidental formatting assertions | Frontend `20261002T204751Z-23762` |
| `owmqnozr` | 0 interface/test-intent inventory | Documentation content review |
| `pqpvxrlw` | 2B shared weigh-in validation | Backend `20261002T205329Z-26058` |
| `owopwsqz` | 1A refusal before migrations/seeding | Backend `20261002T205507Z-26784` |
| `quvkvool` | 14 ADR 0001 implementation clarification | Documentation content review |
| `mwstvuun` | 14 ADR 0006 administrator authorization amendment | Documentation content review |

All named successful runs completed with exit 0. The formatting-only parent
initially exposed seven spelling-dependent assertions; the following revision
fixes only those incidental assumptions, and the combined gate passes. The
latest frontend pass has 348 tests, zero Svelte errors/warnings and a successful
production build. No manual run is presented as a passing watcher result.

**This is an intermediate checkpoint, not completion of the plan.** Next is
2A (router/verified-owner separation), then the remaining 2B helpers and
Phases 3–13. Reporting/query-count consolidation, wrapper-chain collapse,
import staging/order, ingestion/export separation,
frontend feature/draft/settings/chart restructuring and final regressions
are not implemented. Later independent normalization/classification/helper
steps are recorded in the second checkpoint below. No date policy, workbook HTTP contract, schema/model
constant or live-provider behavior has been changed. Remaining documentation,
embedded-web coverage and real-device checks are explicitly open. Rustfmt
is now available in the updated sandbox and is used after Rust edits.

### Second checkpoint — after sandbox formatter update

| Revision | Implemented step | Passing watcher gate |
| --- | --- | --- |
| `xpolyonu` | 2A remove extractor's test fallback; explicit fixture/verified owner precedence | Backend `20261002T211615Z-42714` |
| `wzqtmluw` | 6 equivalent OFF transport characterization | Backend `20261002T211839Z-43907` |
| `myzyopst` | 6 shared field-based normalization, preserving prior outputs | Backend `20261002T212300Z-46834` |
| `zukzykvx` | 6 adopt full HTTP nutrients; remove compatibility filter | Backend `20261002T212523Z-48111` |
| `onqmwooy` | 6 derive invariant registry metadata once | Backend `20261002T212733Z-49442` |
| `svomkzmt` | 2B centralize existing today validation/UTC fallback | Backend `20261002T213121Z-51569` |
| `pyytuosu` | 9A one dynamic device-zone lookup at all five callers | Frontend `20261002T214256Z-55980` |
| `xyqwmrwz` | 8 shared personal-table/reset metadata and schema/spec coverage | Backend `20261002T214822Z-58913` |

All named gates completed with exit 0 after their relevant final source edits.
Rust revisions were formatted with `cargo fmt --all`; frontend changes used
its existing formatter. No root package or dependency installation was made.
This is still an intermediate checkpoint; outstanding checkboxes are not
claimed complete. Owner/router type separation remains the next foundation.

Uncovered validation attempted explicitly:
`cargo test -p tracker-server --features web serves_embedded_web_and_rejects_unknown_api_paths`.
The sandbox's cold Linux compilation timed out at 600 seconds before running
any test. This is **not a pass**. Feature-gated embedded coverage remains open;
use a completed native watcher/explicit run before claiming it. Default
backend and frontend gates above remain green. No live/provider/device checks
or approval-dependent workbook contract changes were attempted.

Paused at the user's request for the pi 1.0/code-mode upgrade. All source
changes above are in separate described revisions. Resume with owner/router
state separation (2A), remaining 2B helpers, then reporting consolidation.
Read the current plan and watcher statuses first; do not treat the timed-out
embedded compilation as test evidence or mark remaining phases complete.

## Phase 1 — Safety fixes and pure deletions

Low risk, independent of later phases.

### 1A. Catalogue loading must not delete the development database

Today bulk catalogue loading (USDA/CNF/OFF) only runs through the ignored test
`spike_all` in `crates/import/src/fdc.rs`. Its helper `spike::fresh_db`
deletes `data/<name>`, and `spike_all` uses `spike.sqlite`, which is the default
`TRACKER_DATABASE` in `.cargo/config.toml` and the database used in
`docs/backups.md` examples. Running ignored import tests can therefore wipe it.

- [x] Add a `tracker-import catalogue <data-dir> <database>` subcommand that
      runs the existing CNF/FDC/OFF importers in their current order, without
      changing importer behavior.
- [x] The command refuses to run against a database containing any personal
      rows (users with diary, weigh-in, recipe, or account data) unless an
      explicit `--allow-existing` flag is given, and never deletes files.
- [x] Change ignored spike tests to write to a temporary directory; remove
      `fresh_db`'s file deletion. Keep them ignored.
- [x] Update `plan.md`'s "Food data spike" instructions to the new command.

Execution note: the safety check conservatively refuses *any* user row,
including inactive owners without activity. Valid personal rows reference
users, so future personal categories cannot bypass this check. OFF CSV/gzip
loads after the four FDC datasets with Canada/US filtering. Import categories
retain independent transactions; the command never claims batch atomicity.
Synthetic tests cover refusal before input reads, explicit opt-in, retained
owner rows, and temporary spike output. A follow-up CLI preflight checks
existing databases before initialization can run migrations or nutrient
seeding; an older synthetic personal database is refused with its schema
version and table count unchanged. The importer retains its own owner check.

### 1B. Remove the legacy trend comparison and interpolated trend

- [x] Remove `TrendComparison`, `compare_trend`, and its ignored test from
      `crates/import/src/macrofactor.rs`.
- [x] Re-audit callers, then remove `trend_weights` and tests exclusive to it
      from `crates/core/src/trend.rs`.
- [x] Replace any mixed legacy tests with direct `causal_trend_weights` tests:
      input validation, same-day averaging, gaps, and causality.
- [x] Keep `compare_expenditure` and current filter tests.

Execution note: caller audit found only the legacy comparison and its tests.
Causal tests now directly cover invalid alpha/weights, empty input, same-day
averaging, unsorted measurements, held gaps and append-only causality.
Retained historical accuracy figures are explicitly labeled historical.

### 1C. Delete dead code found in review

- [x] In `expenditure_history_at`, the `entry_count == 0 => Some(0.0)` branch
      is unreachable because `DailySummary::logged` already requires
      `entry_count > 0`. Remove it, with a test pinning current behavior for
      empty, explicitly complete, and incomplete days.
- [x] Remove AI test-only entry points that duplicate `execute` once Phase 5
      consolidates the request API (track here, do it there).

Execution note: the expenditure-history synthetic fixture now checks empty
intake, an explicitly complete empty day, a complete non-empty day, and an
explicitly incomplete non-empty day using fixed dates. No intake policy or
model parameter changes.

Acceptance: no code path deletes files under `data/`; catalogue loading has a
real command; no interpolated trend implementation or trend comparison remains;
the dead intake branch is gone with behavior pinned by tests.

## Phase 2 — Backend handler foundations

Structural. Removes repeated handler code before anything is moved.

### 2A. Make owner identity a type, not a convention

Today `AppState { database, user_id }` is both the router state (holding the
bootstrap owner) and the per-request owner inserted by `auth::protect`;
`request_context::OwnerState` picks the request extension, with a
`#[cfg(test)]` fallback to router state.

- [x] Split into router state without a user (`AppState { database }`) and an
      `Owner { database, user_id }` extractor available only from the verified
      request extension. `auth::initialize` receives the bootstrap ID
      explicitly. The global Library worker needs only the database and
      constructs an Owner from the actual claimed job's owner, not bootstrap.
- [x] Replace the test fallback with a small test helper that wraps a router
      and injects an `Owner` extension, so tests no longer depend on a
      production code path that only exists under `cfg(test)`.
- [x] Keep authenticated application tests that exercise the real
      `auth::protect` path.

Execution note: extraction now rejects missing request extensions even in
unit builds. The fixture router explicitly supplies synthetic context and
never overwrites an already verified owner. Tests cover missing-extension
401 and verified-owner precedence; authenticated isolation tests passed in
backend run `20261002T211615Z-42714`. The completed type split removes
`OwnerState` and the test-specific production router path entirely. Synthetic
fixtures wrap the real user-free app with explicit Owner extensions; real
auth fixtures use the real router without fixture injection. `with_db` keeps
one connection off the executor and accepts user-free database context.
Type-split gate: `20261002T223505Z-90556`, exit 0.

Additional discrepancy found during the type audit: the classifier handler
imports axum's router `State`, unlike the other personal handlers. A verified
non-bootstrap user cannot classify their own custom food (400). This is pinned
by a real authenticated fixture before correction; the fix must be a separate
behavioral security revision. Characterization gate:
`20261002T223033Z-86188`, exit 0. The separate fix uses the verified
extractor; the authenticated owner can classify their food while a foreign
account is rejected. No paid calls: the fixture has classification disabled.
Fix gate: `20261002T223146Z-88094`, exit 0.

### 2B. Small shared handler helpers

Starting counts in `crates/server/src`: ~60 `state.user_id.clone()`, ~40
`NaiveDate::parse_from_str`, ~35 hand-written `found → 204 / 404` branches.

- [x] `Owner` exposes a `db(|conn, user| ...)` helper that wraps the existing
      `with_db` (keep `spawn_blocking`, one connection per request, and the
      current error-to-status mapping).
- [x] Add a `LocalDate` serde newtype (validated `YYYY-MM-DD`) for path and
      query parameters so invalid dates are rejected during extraction with
      the same `400` status. Check-ins keep their structured `Problem` errors.
- [x] Add `fn no_content_or_not_found(found: bool)` (or equivalent) and use it
      wherever a boolean "found" maps to `204`/`404`.
- [x] Deduplicate weigh-in validation between `add_weight` and
      `update_weight`, and diary local-day validation callers.
Execution note: add/update weigh-ins now share `NewWeight::validate`.
Synthetic validation covers non-positive/non-finite mass, recorded local-day
consistency, zone and timestamp failures. Diary callers already share
`valid_local_day`; no separate local-day policy was introduced.

- [x] Do not change `today` defaulting yet; centralize it in one function so
      Phase 3 can change it in one place.

Execution note: request `today` validation/defaulting is centralized in
`reporting_today`; `utc_today` owns the shared server-clock fallback, including
legacy report/target wrappers and future-goal validation. Accepted spelling
and omitted-date UTC behavior are preserved, not silently canonicalized or
changed to the report end date. Backend `20261002T213121Z-51569` passed.

Execution note: personal queries now use `Owner::db`, which moves ownership
into the existing blocking connection helper and supplies a borrowed user ID.
All personal-handler owner-ID clones are gone. Auth session bookkeeping keeps
its own token/account copies; the global worker uses user-free DB context.
Import confirmation retains its distinct detailed-error mapping and moves
Owner fields instead of cloning them. Gate `20261002T223824Z-92331` passed.

Empty mutation responses now share `no_content_or_not_found` at all fourteen
204/404 mappings. Other outcomes (e.g. staging retry's 202, or JSON payload
lookups) retain their distinct policies. Boolean and endpoint tests passed:
`20261002T224135Z-94248`, exit 0.

Date characterization found another discrepancy: plain diary-list and
`/summary/{date}` read lookups currently accept arbitrary date strings (200,
empty data, no writes); report/write routes reject invalid dates (400).
A synthetic endpoint fixture pins the former behavior in
`20261002T224448Z-97217`, exit 0. Keep those legacy read lookups unchanged
while introducing LocalDate on already-validated paths/queries; tightening
those two endpoints requires its own behavioral decision, not a silent move.

LocalDate now validates already-validated date paths/queries at extraction,
stores the parsed day, and preserves client spelling. Report today parameters
share this type and UTC defaulting no longer re-parses validated dates.
Body validators reuse the same parsing policy without changing their HTTP
400 mapping. Check-ins retain structured Problem errors. Legacy unvalidated
read lookups remain explicitly unchanged, as characterized above. Date
extraction/mutation/no-write gate: `20261002T225135Z-6337`, exit 0.

### 2C. Remove transport types that mirror db types

- [x] Where a server struct is a field-for-field copy of a db struct
      (candidates: `DiaryEntry`/`DiaryNutrient`, `Weight`, `ProfilePayload`),
      derive `Serialize` on the db type and delete the copy.
- [x] Keep server types where JSON differs: e.g. `DailySummary` stores
      nutrients as `(String, f64)` tuples but responds with `{key, amount}`
      objects; `Food` applies USDA display-name formatting.
- [x] Add response-shape tests before each removal (invariant 11).

Execution note (2C): the real profile, weigh-in list and diary endpoints
are pinned against literal response bytes (including field order, nulls,
booleans and nutrient objects). Characterization passed before removal
(`20261002T201836Z-9918`). The db types now serialize directly; profile
also deserializes directly with the existing handler/db validation intact.

### 2D. Move inline SQL out of handlers

- [x] Move into `tracker-db`: `food_detail`'s food/barcode queries,
      `diary_dates`, `diary_balance`'s date query, and the
      `import::save` weigh-in existence check.
- [x] Reporting SQL (macro first-date query, prior-freeze `UPDATE goals`) moved
      to db in Phase 3 (gates recorded below).
- [x] Library job SQL moved in Phase 4; owner/state predicates and caller
      transaction boundaries are covered by the recorded reconstruction gates.

Execution note (2D): `foods::detail_metadata` owns availability filtering;
`foods::barcodes` retains the existing barcode query. `diary::dates` supplies
both unbounded and inclusive-range dates with live-row/owner filtering.
`weigh_ins::exists_at` preserves timestamp/zone identity and the original
inclusion of tombstones. Synthetic query tests cover visibility, deleted
rows, date bounds, owner separation and import identity. No payload changes.

Acceptance: no handler clones the owner ID manually; date parsing and
found-status mapping each have one implementation; owner identity in personal
handlers can only come from the verified request; JSON responses unchanged.

## Phase 3 — Reporting module and consolidation

Addresses R2, N1–N4, part of N8. Highest-value backend phase. Do the
structural move first, then consolidation in separate revisions, then each
behavioral correction in its own revision.

Starting implementation: `formula_prior_for`, `program_prior`,
`expenditure_history(_at)`, `target_for_day(_at/_with_history)`,
`program_week_start`, `weight_trend`, `today_summary`, `diary_balance`,
`expenditure_series`, `week_target`, `preview_prior` in `main.rs`;
`programs.rs`, `check_ins.rs`, `macro_reports.rs`; `db/summary.rs`.

### 3A. Move (structural)

- [x] Create `crates/server/src/reporting.rs` (or `reporting/` if it grows)
      holding evidence preparation, history assembly, causal fallback, and
      target policy. Route handlers for these endpoints stay thin.
- [x] Replace `use super::*` in `check_ins.rs` and `macro_reports.rs` and
      `crate::` root-private imports in `programs.rs` with explicit imports
      from `reporting`.

Execution note: reporting now owns evidence/history/priors/targets and
summary, balance and weight-trend orchestration. Those route handlers are
thin; transport field ordering and numeric/date policies are unchanged.
Check-in/macro/program consumers (including tests) use explicit imports;
root-private report aliases and wildcard dependencies are removed there.
Gate `20261002T231818Z-59475` passed with no source unused-import warnings.
Repeated fallback/computation rules are deliberately retained for 3B–3C.

### 3B. One implementation of each rule (structural)

- [x] **Causal fallback**: one function fills missing model `trend_kg` from
      `causal_trend_weights`; replace the three copies in `today_summary`,
      `weight_trend`, and `programs::reports`.
- [x] **Same-day averaging**: one `tracker-core` function produces daily mean
      weights; used by `causal_trend_weights` and evidence preparation.
- [x] **EWMA constant**: one named constant replaces the repeated `0.1`.
- [x] **Daily intake policies**: name the two existing policies in one place
      and test them:
      - *model evidence*: day is `logged` (before today, non-empty, not marked
        incomplete); used by inference;
      - *display intake*: non-empty and not marked incomplete, including today;
        used by macro and balance views.
- [x] **Prior freezing**: move the `UPDATE goals SET prior_mean…` into
      `tracker-db` next to `freeze_default_prior`; keep it inside the existing
      transaction boundaries and distinct from pure projections.
- [x] Keep numeric inference in `core`, SQL in `db`, orchestration in
      `reporting`.

Execution note: macro first-date selection now uses
`diary::first_date_through`, preserving inclusive scope and live/owner filters.
Tests cover empty/bounded/foreign/deleted data, retaining the existing latest
usage assertion before the added empty-day mutation. Backend
`20261002T235014Z-93696`, exit 0. Reporting SQL is in db; library job SQL
remains a separate Phase 4 task.

Execution note: `programs::freeze_program_prior` owns the legacy null-mean
UPDATE alongside default-prior freezing. The helper is owner-scoped, never
commits independently, and is called only for goals from that owner's timeline.
Existing valid caller writes, partial-prior handling and check-in transaction
boundaries are preserved. Tests cover foreign refusal, repeat freezing and
rollback. Backend `20261002T234433Z-86192`, exit 0. The first fixture had
overlapping raw program intervals and was corrected, not treated as a pass.

Execution note: core daily mean grouping is shared by causal trend and model
evidence. Existing arithmetic order is explicit: incremental EWMA means versus
sum-then-divide model means. These are not interchangeable in floating point
(e.g. finite extreme weights overflow only the latter); unifying rounding would
change inference. Stable within-day order and both numerical policies are
retained. Backend `20261002T234141Z-84394`, exit 0.

Execution note: `reporting/trend.rs` is the only server causal EWMA call,
using the unchanged named 0.1 constant. Missing model trend filling is shared;
program/trend views retain exact-day lookup, today summary retains held latest
observed trend and skips fallback when model trend exists. Invalid-input
error/empty policies remain caller-specific. Calendar ordering of latest
observations (including extended years) remains numeric, not lexical.
Backend `20261002T233934Z-83180`, exit 0.

Execution note: `reporting/intake.rs` names model-evidence versus display
intake. Inference retains `logged`; macros/balance retain non-empty,
not-incomplete display (including today). Balance's live-date query already
ensures non-empty days. Matrix and unknown-versus-known-zero tests pass;
backend `20261002T233050Z-74994`, exit 0.

### 3C. Remove repeated computation (structural; equivalence-tested)

Starting behavior:

- `diary_balance` calls `target_for_day_at` per day without a history, so a
  100-day range runs up to 100 full inferences.
- `today_summary` infers twice (target, then trend) and loads weights again.
- `macro_reports` calls `program_week_start` and `programs::for_date` per day.
- `expenditure_history_at` runs three queries per day over the whole history.
- `programs` list/detail build every program's full report to return a list
  or a single program.

Work:

- [x] Compute one history per request and pass it to every target/trend
      lookup in that request (`diary_balance`, `today_summary`, macro reports).
- [x] Load daily summaries for a date range in one query (preserving
      completeness and the all-entries-known nutrient rule), and preferences
      and the program timeline once per request.
- [x] Separate program summary projection from full report materialization;
      `GET /programs` returns summaries without building every chart series;
      detail builds one program.
- [x] Equivalence tests compare old and new outputs on synthetic fixtures
      before the old path is deleted.
- [x] Query-count tests: `/diary/balance` and `/summary/today` do not scale
      inference with the number of days; history evidence loads in a bounded
      number of queries.
- [x] Do not add a process-wide cache.

Execution note: `summary::for_range_at` now provides sparse inclusive
range totals in one statement; existing per-day consumers are not yet replaced.
A synthetic equivalence matrix compares every day to `for_day_at`, covering
owner/tombstone filtering, complete/incomplete/empty/today days, missing
nutrients, all-entries-known and known zeroes. Test-only rusqlite tracing
asserts one executed statement. Trace is a dev dependency feature only.
Backend `20261002T235443Z-96778`, exit 0. Inference evidence now consumes
the range loader: equivalence against the original per-day history passes
on missing/incomplete/tombstoned/foreign/current-day data, and executed-query
counts stay identical for 10 versus 40 days (bounded at eight). Backend
`20261003T002304Z-14590`, exit 0. Request-level history/preference/timeline
reuse remains next; temporary legacy comparison is removed after this gate.

Request orchestration now infers once for balance and today summary; macro
reports already pass one history. Empty balance ranges still skip inference.
Tests compare shared versus independent-day targets across a program restart
and saved check-in; query traces assert one evidence load for 10/40-day
balance and summary requests. Temporary full legacy-history copy removed
after its equivalence gate; independent daily intake checks are retained.
Backend `20261003T002506Z-15560`, exit 0. Preference/timeline/weight reuse completed next: `PreparedHistory` retains
request-local inputs; `TargetContext` reuses timeline and week-start policy.
Balance/macro display summaries use range queries too. Today summary reuses
its loaded weights. Trace tests assert one timeline/preference/history load
for balance, and full-range target selection matches independently loaded
daily timelines across saved targets and resets. Backend
`20261003T002712Z-16627`, exit 0. Program projection then separated: list computes summary fields with
borrowed iterators, without chart vectors; detail materializes one selected
program. The request-local source reuses timeline, weights and history.
Full serialized reports match the temporary legacy materializer across
implicit/archived/restarted programs and saved targets; existing endpoint
ownership/deletion/target tests pass. Backend `20261003T002917Z-17774`,
exit 0. The temporary materializer is removed in the following cleanup.

### 3D. Make "today" explicit (characterize, then behavioral)

Approval recorded: the user explicitly approved the additive phone-local
`today` parameters and check-in calculation-date evidence boundary.
Fixed-date midnight characterization passed: `20261003T001515Z-6050`.

Implementation: weight-trend and target endpoints accept optional validated
`today`; frontend callers send the phone-local day. Check-ins accept optional
`today`, with explicit `as_of` taking precedence; omission of both retains
historical week-boundary confirmation. Inference stops the day before the
calculation date, with that date as its completeness boundary (not UTC).
Current confirmation sends both parameters. A fixed future-date fixture
checks inferred target equivalence and exclusion of later measurements.
Program-report date policy is documented, not changed. Backend gate
`20261003T001911Z-11781` and frontend `20261003T001823Z-10979` passed
after final relevant source edits. Both formatters succeeded. Server-clock
wrapper cleanup subsequently passed `20261003T003057Z-18820`: server
history/target and db summary clock-overload pairs are removed, all callers
are explicit. Legacy date-summary still uses the one request-context UTC
fallback; import energy comparison reads totals without consulting a clock.
The temporary program materializer was also removed after its gate.

Implemented date policies (also in `docs/report-date-policy.md`):

| Endpoint | `today` source |
| --- | --- |
| `/expenditure`, `/summary/today`, `/diary/macros`, `/diary/balance` | phone (`today` query), UTC fallback |
| `/weight-trend`, `/targets/{date}` | optional phone `today`, UTC fallback |
| `/check-ins/{date}` (week start) | explicit `as_of` before `today`; legacy omission uses week boundary |
| `/programs`, `/programs/{id}` | the `date` parameter itself is treated as today, unchanged |
| `/summary/{date}` | request-context UTC fallback, unchanged |
| `POST /goal` future-start check | server UTC, unchanged |

The original midnight mismatch between Weight and Expenditure and the
check-in evidence cutoff was corrected in the approved behavioral revision.
Remaining legacy UTC policies are documented, not silently changed.

- [x] Characterize each case with fixed-date fixtures: report/target/check-in
      boundaries, program end-date semantics and legacy completeness matrices;
      retained UTC goal validation is pinned by the final fixture below.

Final date characterization: confirmed-start metadata validation has a private
clock seam, preserving prior/date/reference error order and the exact deferred
UTC clock call. Fixed past/current/future inputs demonstrate that a phone day
ahead of UTC does not authorize a future goal; the legacy extra today body
field remains ignored. Invalid prior/date/reference metadata never reads the
clock. Configuration validation remains db-owned and HTTP/schema/model
behavior is unchanged. Backend `20261003T065634Z-81697` passed: 35 core,
82 db, 25 import (15 ignored), 3 CLI, 204 server and doc suites. Goal source
mtime predates started_at (fd check); Rust formatting passed. Existing upstream
proc-macro-error2 future-compatibility warning remains. This closes the missing
legacy date fixture without adopting a new phone-date goal policy.
- [x] Behavioral revision (approved): accept an optional `today` on
      `/weight-trend`, `/targets/{date}`, and check-ins (additive), send it from
      the frontend, and use the calculation date as the evidence boundary for
      check-ins. Keep current-week versus historical check-in evidence limits.
- [x] Remove the server-clock variants (`expenditure_history`,
      `target_for_day`, `summary::for_day`) once no caller remains; the server
      clock fallback lives in exactly one function.
- [x] Document the program-report date policy explicitly rather than changing
      it unless the user approves.

### 3E. One Progress request (additive, optional)

- [x] Evaluated (not adopted): the Progress dashboard currently calls `/summary/today`, `/expenditure`,
      `/weight-trend`, and `/programs`, each recomputing history. Evaluate an
      additive endpoint returning these together from one history. Adopt only
      if it removes frontend orchestration as well as server work; keep the
      existing endpoints for other views.

3E decision: retain the current endpoint surface for now rather than add
a combined API and another compatibility path during structural backend
work. The current dashboard orchestration is small; the bounded per-request
work and shared policies satisfy Phase 3 acceptance without an aggregate
endpoint or cache. Re-evaluate only if the later frontend report ownership
work yields a simpler single contract. This optional endpoint is not added.

Tests throughout: prior-only/missing data, carried uncertainty, program
isolation, historical edits, default and deleted programs, preferred week
start, saved/inferred/imported target precedence (including default
maintenance and mid-week restarts), and fallback. Cross-view tests show
summary, trend, program dashboard, macro report, and check-in agree when their
date policies agree.

Acceptance:

- `causal_trend_weights` is called from one server location.
- No server-clock `_at`/non-`_at` pairs remain; one function owns the fallback.
- Query-count tests pass for balance and today summary.
- No model constants, evidence thresholds, estimates, program semantics, or
  uncertainty interpretation change.

## Phase 4 — Finish splitting the server

Addresses R1 and the rest of N8. Structural.

- [x] Extract remaining handler groups from `main.rs` into feature modules,
      each owning its route registration and transport types: foods
      (search, favorites, barcode, detail, nutrients, usage), diary, weigh-ins,
      profile/preferences, goals/targets, recipes, custom foods.
- [x] Leave startup, maintenance dispatch, the `--with-pass-cli` launcher,
      embedded web asset hosting, and route composition in clearly named entry
      modules (`main.rs` plus e.g. `web_assets.rs`).
- [x] Move the library-import job state machine SQL from
      `crates/server/src/library.rs` into `tracker-db::library`, which already
      owns `claim`, `fail`, `delete`, and `reviewed` for the same table. The
      server keeps scheduling and AI calls only.
- [x] Move `main.rs` tests with their handlers; keep authenticated application
      tests.
- [x] Introduce a small Rust test fixture module per crate for repeated setup
      (users, foods with nutrients, weigh-ins, programs); there are ~20 copies of
      `INSERT INTO users(id) VALUES ('test-user')` in `main.rs` tests alone. If
      fixtures are needed across crates, use a `test-support` feature on
      `tracker-db` rather than duplicating them.

Execution: foods transport and route registration now live in `food_api.rs`;
name-formatting, remote barcode/cache and nutrient-definition unit tests move
with them. Library/describe/classifier/recipe-import use the food wire type
explicitly from its owner. Application endpoint tests remain at the root
until the integration-fixture move. Backend `20261003T003446Z-20666`, exit 0.
An initial extraction boundary was wrong (duplicate definitions); it was
corrected before this completed gate and is not counted as validation.

Remaining transport moves passed individually: request context
`20261003T003604Z-21307`, weigh-ins `20261003T003728Z-22138`, settings
`20261003T003844Z-22922`, recipes `20261003T003947Z-23501`, custom foods
`20261003T004108Z-24245`, diary `20261003T004225Z-24967`, goals
`20261003T004401Z-25818`, reporting routes `20261003T004527Z-26572`.

`main.rs` now has 126 lines including its launcher test. `application.rs`
owns route composition; `web_assets.rs` owns embedded fallback behavior.
Feature tests move with handlers, multi-feature contracts stay at the
application boundary, and real auth fixtures still wrap the actual router.
Root-private report aliases are removed from recovery tests too. Entry
split backend gate `20261003T004735Z-27670`, exit 0, with no source warnings.
The uncovered embedded-web test was attempted again in the sandbox and
timed out after 600 seconds in cold Linux dependency compilation, before
any test ran. It is still NOT a pass. No runtime suite or real-device gate
is inferred from this structural move.

Library SQL extraction subsequently passed in two steps: handler/startup
transitions `20261003T011316Z-46900`; reconstruction persistence and ingredient
visibility `20261003T011634Z-49306`, both exit 0. The server retains provider
input resolution and scheduling but no production SQL. Db APIs are owned,
caller transactions still commit at the same boundaries, staged physical
child replacement versus existing-child tombstones remain distinct, and
exported nutrition stays untouched. Tests cover queue scope, repeated
dismissals, restart semantics, rollback and foreign/hidden/deleted inputs.
The staged release/import/finalize sequence is not made batch-atomic; no
new late-result state policy is silently introduced.

Shared fixtures now live behind the db `test-support` feature and server
`cfg(test)` file setup. Server/import dev dependencies opt in; production
builds do not. Fifteen repeated file setups are replaced without changing
temporary-directory lifetime, and db/import/check-in/library fixtures reuse
explicit users, catalogue foods, noon-UTC weights and stable-ID maintenance
programs. Unknown versus known-zero nutrients and owner scope are tested.
Fixes to the helper static nutrient-key lifetime and a retained directory
reference were validated, not counted as earlier passes. Backend
`20261003T012340Z-52884`, exit 0. Final production-code audit completed:
classifier/serving projections moved to db with distinct 400/404 missing
outcomes (`20261003T012611Z-54350`), and nested account/recovery modules
now name their dependencies (`20261003T012928Z-55960`). Both exit 0.
No production wildcard-parent imports or SQL remain outside the listed
auth/recovery/maintenance/export exceptions. Existing test-module wildcards
are not broadened or claimed removed; new/moved feature tests use explicit
imports. Embedded-web and real-device acceptance remain unconfirmed.

Acceptance: `main.rs` contains only module declarations, startup, and route
composition (target: under ~150 lines outside tests). No feature module uses
`use super::*`. No `conn.execute`/`query_row`/`prepare` in server feature
modules except `restore`, `maintenance`, `auth`, and personal-data export
until Phase 8. HTTP paths, payloads, status codes, body limits, auth wrapping,
and embedded asset behavior unchanged.

## Phase 5 — Collapse wrapper chains into explicit inputs

Addresses the wrapper-chain finding and N7. Structural, per chain.

Chains found:

| Area | Functions |
| --- | --- |
| Search | `search_groups` → `_filtered` → `_at_time` → `_for_logging` |
| Recipes | `create` / `create_with_items` / `create_in`; `update` / `update_with_basis` / `update_with_items` (11 positional arguments, two bools) |
| Custom foods | `create` / `create_from_import` / `create_with_reference` |
| Goals | `set_goal` / `set_percent_goal` / `start_program` / `start_program_with_target` |
| Check-ins | `check_in` / `check_in_at` |
| Diary | `transfer_entries` / `transfer_entries_at`; `last_used` / `last_used_at_time` |
| Summary | `for_day` / `for_day_at` (removed in Phase 3) |
| AI | `request` / `request_traced` / `request_checked` (+ test-only `request_with`, `request_checked_with`) |

- [x] For each chain, introduce one input struct (e.g. `SearchQuery`,
      `RecipeInput`, `ProgramStart`) with named fields and defaults, and one
      function. Replace positional booleans with named fields or enums.
- [x] Preserve meaningful policy that a wrapper encoded. In particular,
      `recipes::update_with_basis` keeps the saved item yield and import source;
      express that as an explicit field (e.g. `keep existing` versus `replace`)
      rather than deleting the behavior.
- [x] AI: keep one validator signature (`Result<(), &'static str>`), with the
      text, web, and choice inputs as the distinct capabilities. Tests call
      `execute` through a single test hook.
- [x] Move test-only setup to fixtures when tests are the only reason a
      wrapper exists.

Execution: search now has one `SearchQuery` input and one grouped-search
operation, replacing all four wrappers. Repair/describe defaults still allow
incomplete foods; clock-time, source and core-macro restrictions remain
explicit fields, with the same filtering/ranking/limits SQL. All callers
and policy tests use the input. Backend `20261003T013208Z-58964`, exit 0.
Recipe metadata preservation versus explicit clearing was characterized
first (`20261003T013539Z-60874`). Recipe creation/update now use named
`RecipeInput`/`RecipeUpdate` records; `MetadataUpdate` states keep versus
replace (including clear). The two update booleans are named fields.
`create_in` remains crate-private transaction composition for entry-only
snapshots, not another public creation policy. Validation/error ordering,
metadata-read/write transaction boundaries and imported-nutrition policy
are unchanged. Backend `20261003T013841Z-63041`, exit 0.
Custom-food creation now has one `CreateCustomFood` input/operation;
staging resolution and portion reference are explicit optional fields.
Owner/category/review guards, original staged payload and immutable
reference policy remain unchanged. Backend `20261003T014153Z-64610`, exit 0.
Program changes now use one `ProgramInput`/operation. `ProgramStart`
distinguishes undated recorded-coverage configuration from a confirmed
chronological boundary with prior/optional target; exactly one signed rate
mode is still required. Configuration supersession, coverage binding,
confirmed-boundary validation and interval/target preservation remain
unchanged across CLI/server/recovery fixtures. Backend
`20261003T014609Z-66423`, exit 0. Check-in now uses one `CheckInInput`;
boundary confirmation defaults `as_of` to week start, while current-week
callers explicitly override it. Program selection, saved-target key and
caller-owned transactions are unchanged. Backend `20261003T014841Z-67713`,
exit 0. Diary lookup now uses `UsageQuery`; transfer uses `TransferInput`
with explicit move/copy and uniform/per-entry timestamps. Latest versus
meal-time fallback, paired measure/amount, caller-recorded destination day,
snapshot preservation and all-or-nothing ownership checks are unchanged.
Backend `20261003T015113Z-68945`, exit 0. AI now has one request operation
with explicit text/image, web and choice input variants and static-result
validation. Choice membership remains mandatory at its classifier caller;
legacy boolean-validation callers keep their `invalid_proposal` trace code.
Trace is returned consistently and callers explicitly select `.result`.
All synthetic calls go through one execution hook; fixture plan setup owns
synthetic routing, not a duplicate retry loop. Complete/parse test-only
entry points and checked/traced/web/choice wrapper chains are removed.
Provider bodies, capability failures, preflight rejection, fallback limits
and redaction remain unchanged. Backend `20261003T015748Z-71556`, exit 0.
Tests use only loopback mocks; no live-provider checks or paid calls occurred.

Acceptance: each listed area has one public entry point per operation; no db
function takes more than one positional boolean; preserved defaults are tested.

## Phase 6 — Consolidate Open Food Facts normalization

Addresses R4 and part of N13. Structural first; output differences are
documented behavioral changes.

Starting files: `crates/server/src/off.rs`, `crates/import/src/off.rs`.

Known difference: the CSV table maps more nutrients than the HTTP adapter
(ALA, EPA, DHA, soluble and insoluble fibre, chromium, molybdenum, chloride).
The HTTP request already fetches all `nutriments`, so unification will add
these to barcode lookups.

- [x] Characterize HTTP and CSV outputs on equivalent synthetic inputs first.
      Equivalent fixture passes (`20261002T211839Z-43907`): common values,
      kcal/kJ and mg/µg conversion, unknown versus zero, UPC-E, brand, yield.
      Additional discrepancy: CSV unnamed/numeric servings use `1 serving`;
      HTTP uses `1 serving (<mass> g)` and relabels bare gram text. Preserve
      this presentation policy explicitly; do not silently unify those names.
      Phase 6 is independent of the remaining owner type migration.
- [x] Put shared normalization in `tracker-import` (the server already depends
      on it): nutrient mapping, unit conversion, kcal/kJ fallback and
      plausibility limit, brand extraction, barcode storage exceptions (8-digit
      codes), and serving interpretation. Keep transport/I/O out of `core`.
- [x] Shape: the normalizer takes a field lookup keyed by OFF field name
      (e.g. `Fn(&str) -> Option<f64>` / `Option<&str>`). The CSV adapter
      resolves header indices once and looks up by index; the HTTP adapter
      reads JSON. Do not build JSON objects per CSV row.
- [x] Keep HTTP rate limiting, timeouts, miss behavior, and deduplication;
      keep CSV streaming, gzip, and country filtering.
- [x] Separate behavioral revision: adopt the larger nutrient set for HTTP,
      documented and tested.
- [x] Tests: kcal/kJ fallback, zero versus missing nutrients, mg/µg
      conversion, eight-digit barcodes, absent servings, volume without density.

Execution note: `tracker_import::off::normalize_product` now owns the
mapping, validation, energy and unit conversions, brand/barcode and serving
normalization. CSV resolves header indices once and supplies borrowed fields;
HTTP supplies JSON field lookups. Transport scheduling/I/O are unchanged.
`ServingNames` explicitly preserves the characterized display conventions.
Structural gate: backend `20261002T212300Z-46834`, exit 0. The separate
behavioral revision removes the eight-key HTTP compatibility filter and
tests all eight added fields with registry units. Behavioral gate: backend
`20261002T212523Z-48111`, exit 0. ADR 0003 records the change; existing cached
foods are not rewritten. Phase 6 normalization and its gates are complete.

Acceptance: one nutrient table and one normalization implementation, exercised
by both adapters.

## Phase 7 — MacroFactor import without round-trips

Approval recorded: the user explicitly approved replacing the workbook JSON
round-trip with a short-lived, owner-scoped server staging ID. Keep preview
review/revalidation, ownership isolation, expiry and repeated-confirm safety;
implement the HTTP-contract change in a separate behavioral revision.

Addresses R3 and N9.

Starting behavior:

- The preview returns the entire workbook to the browser as
  `workbook: number[]` (JSON numbers, up to 32 MB uploaded), and the browser
  sends it back on confirm.
- The server writes the workbook to temporary files three or four times
  (weights, library, profile/targets/partial days, goal).
- Confirmed food rows are re-serialized to CSV (`csv_from_preview`), written to
  a temporary file, and re-parsed by `macrofactor_food_log::import`.
- Workbook import order is written twice: `crates/import/src/main.rs` and
  `crates/server/src/import.rs::save`.

Work, structural first:

Execution foundation: the unchanged review wire record, preview CSV parsing
and edited-row preflight now live in `tracker-import`. Original source labels
(including numeric unknown columns) and known zeroes remain in the preview;
canonical nutrient resolution remains separate. Tests pin editable invalid
dates, impossible/ambiguous local times and the old scalar-versus-product
overflow distinction. Backend `20261003T020929Z-75923`, exit 0. CSV CLI
row identity/streaming and direct reviewed-record save are still next.
Repeat filename/raw-row identity, tombstones and owner scope were pinned
before persistence sharing (`20261003T021508Z-78391`). Streaming CLI keeps
raw indices/header order; reviewed save keeps compressed reviewed indices
and the same virtual filename. Snapshot/statistics equivalence against the
old CSV round-trip passed (`20261003T021841Z-80056`). Production server
serialization and food-log temp files are now deleted; edited confirmation
reimport and direct-record gates pass (`20261003T022018Z-81000`). All exit 0.
A frozen test-only serializer remains solely as an independent equivalence
reference; it is not called on the import path. Workbook temp files remain
next.

Workbook preview and confirmation now each open one borrowed-memory XLSX
reader, reused across categories; the CLI opens one file reader. Import
helpers accept that explicit reader. Production workbook temporary files
are removed. Synthetic OOXML tests compare file/memory results, repeated
weight identity, UTC storage, missing optional library sheets and later
category failure without undoing earlier committed categories. Formatting
succeeded; backend `20261003T022830Z-84168` passed, exit 0. The owner-scoped
staging contract is still outstanding; workbook bytes still travel in JSON.

Also removed redundant validator-argument parentheses left by Phase 5;
provider metadata/redaction expressions are unchanged and tests pass.

- [x] Move food-log record parsing/validation into `tracker-import`; preview
      and confirm use the same parsed-record type and validation. The server
      still revalidates client-edited preview values. Separate canonical
      nutrient keys from source header labels without changing the preview
      payload.
- [x] Save reviewed records directly; delete `csv_from_preview` and food-log
      temporary-file plumbing. The CSV CLI becomes an adapter over parse+save,
      preserving filename/row-index identity; add reimport tests first.
- [x] Open the workbook once from memory (calamine supports readers over a
      `Cursor`) and pass the opened workbook to each import function instead of
      a `&Path`. Remove the remaining temporary files.
- [x] One workbook import function owns ordering for both CLI and web: dated
      diary/weight evidence before binding the undated goal configuration,
      with an option for the web flow's edited weights to replace workbook
      weights.
- [x] Behavioral/contract revision (approved): stop round-tripping the
      workbook through the browser. Options: a short-lived, owner-scoped server
      staging ID, or the browser re-uploading the original file with the
      confirmed rows. Document the request change. Until then, at minimum
      keep it out of deep Svelte reactivity (Phase 11).
- [x] Characterize partial failure across workbook categories; do not claim
      whole-import atomicity unless deliberately implemented separately.
- [x] Tests: snapshots, unknown nutrients, edited and skipped rows, invalid
      and ambiguous local times, limits, repeated imports, owner separation.

Acceptance: no temporary files or CSV re-serialization in the import path;
CLI and web share the workbook ordering function; repeat-import semantics
unchanged.

Workbook ordering is now owned by `macrofactor::import_workbook` with explicit
before/after metadata hooks: CLI retains its earlier weight import and web
retains reviewed weights/diary after metadata. Both bind undated goals last.
Category transactions are unchanged. A failing reviewed-evidence hook leaves
earlier completeness commits intact and does not bind a goal. Backend
`20261003T023534Z-88825` passed, exit 0; formatting succeeded.

Approved upload contract implemented: `workbook_id` replaces bytes in JSON;
retention is owner/database-scoped, 30 minutes, two per owner, 64 uploads and
128 MiB globally. Confirmation leases serialize each upload and release on
all outcomes; retry retains original expiry and existing repeat/tombstone
semantics. Memory readers borrow retained bytes without copying. Restart
requires re-upload; raw workbook JSON is rejected. This is separate from
durable Library repair staging. Contract: `docs/macrofactor-import.md`.
HTTP tests cover byte exclusion and foreign-owner rejection; isolated store
tests cover expiry, database scope, concurrency and limits. Backend
`20261003T023945Z-91245` and frontend `20261003T023736Z-89879` passed, exit 0;
Rust/frontend formatting succeeded. Device acceptance remains unconfirmed.

## Phase 8 — Give personal-data formats one home

Addresses R9. Structural isolation before deduplicating policies.

Personal export currently lives in `crates/server/src/import.rs` alongside
MacroFactor ingestion; table lists are repeated in `import.rs` (`USER_TABLES`),
`restore.rs` (`spec(...)` list and a second name list), `restore/portable.rs`,
and maintenance reset ordering.

- [x] Separate MacroFactor ingestion from personal export/reset/recovery.
- [x] Inventory export table lists, restore specs, ownership checks,
      dependencies, defaults, format identifiers, and reset ordering.
- [x] Consolidate shared table knowledge where semantics match; encode
      differing operation policies explicitly.
- [x] Preserve foreign-key ordering, natural-key/NULL identity rules,
      tombstones, dependency bundling, hidden variants, consistent snapshots,
      portable identity remapping, graph limits, cycle rejection, conflict
      preview/revalidation, keep/replace review, obsolete child removal,
      atomic writes, canonical-only program import, fresh-database restore
      refusal-to-overwrite, and recovery-only compatibility upgrades.
- [x] Tests: table coverage and round-trips across all personal categories;
      credential/session exclusion; foreign owner rejection; repeat import;
      malformed dependencies; overlapping programs; concurrent changes;
      rollback.
- [x] Migrations unchanged.

Execution note: `personal_data.rs` now owns the matching direct-owner table
list, food-child list and existing foreign-key reset order. Export and
recovery share eligibility names, but recovery retains its own natural-key,
NULL/default and dependency policies. Schema coverage follows foreign keys
transitively from users, requiring classification even for new child tables
without `user_id`. It explicitly excludes identity/access/share bookkeeping
from personal export/recovery and direct reset. A separate test checks
recovery spec coverage; every direct-owner table must have explicit reset SQL.
Backend `20261002T214822Z-58913` passed. Ingestion/export separation and the
remaining format inventory are still open; Phase 8 is not wholly complete.

Phase 8 follow-up: `personal_export.rs` now owns unchanged snapshot/CSV/reset
code and its tests; all recovery, portable, maintenance and account callers
reference it explicitly. Routes, format IDs, body limits and transactions
are unchanged. No compatibility aliases remain in MacroFactor ingestion.
Policy inventory: `docs/personal-format-inventory.md`. Existing classified
schema, recovery, portable/program, account and maintenance suites pass:
backend `20261003T024152Z-92373`, exit 0. Formatting succeeded. This is
structural isolation, not generic policy merging or manual acceptance.

Acceptance: a test fails if a personal table is added to the schema without
being classified for export, restore, and reset.

## Phase 9 — Frontend foundations and feature directories

Addresses R7, R10 (just in time), and N13.

### 9A. Shared request and date helpers

- [x] Add `postJson`/`putJson` (or a `json(body)` init helper) to `api.ts`;
      replace the ~45 hand-written `content-type`/`JSON.stringify` blocks.
      Never set JSON content type for `FormData`.
- [x] One `deviceTimeZone()` helper replaces the five
      `Intl.DateTimeFormat().resolvedOptions().timeZone` lookups.
- [x] One helper builds report query strings with the phone's `today`.

Execution note: `api.ts` owns the device-zone lookup beside `localDay`.
All five callers use it; Settings retains its prior explicit UTC fallback.
The helper is not cached, so a runtime device-zone change is respected.
Frontend run `20261002T214256Z-55980` passed after formatting and final edits.

Phase 9A follow-up: `json(body)` replaces every production handwritten JSON
header/serialization pair across 22 callers without changing methods,
credentials, cache or error policy. FormData remains untouched. `reportQuery`
replaces report/check-in query construction and retains explicit historical
calculation dates; its default reads the phone at use time. Tests cover
zero/null/omission, encoding and midnight changes. Frontend
`20261003T024439Z-94348` passed: 351 tests, zero diagnostics, static build;
formatting succeeded. Direct fetch callers remain for Phase 11.

Phase 9B first group completed under `web/src/lib/accounts/`: auth/private-
owner implementations and tests, AuthGate, Account/Password/Username settings,
AdminAccounts/AdminTabs and their tests. The user deleted the old copies;
external imports point directly to accounts, with no re-export bridges.
Post-deletion frontend `20261003T025442Z-5712` passed: 351 tests, zero
diagnostics, successful static build. Changes are structural imports only;
formatter was not rerun because its invocation was denied. Remaining groups
will use user-executed move commands first, then targeted import updates.
AI group also completed under `web/src/lib/ai/`: logging/log browser,
routing, trace/working UI and diagnostics/routing/logging tests. User moved
the files; relative API imports and consumers now reference their owners
directly, including raw-component test imports. Post-edit frontend
`20261003T030227Z-14522` passed: 351 tests, zero diagnostics, static build.
Only import paths changed; no formatter rerun (prior invocation denied).
Personal data-transfer group completed under `web/src/lib/data-transfer/`:
PersonalDataImport, RestoreReview, shared wire records/category declarations
and behavior tests. User moved files; Settings and shared API imports now
point directly to their owners. Post-edit frontend
`20261003T030402Z-16317` passed: 351 tests, zero diagnostics, static build.
Only import paths changed; formatter not rerun (prior invocation denied).
Chart rendering/math group completed under `web/src/lib/progress/charts/`:
TimeChart plus axis, lines, tooltip and window helpers/tests. User moved
files; chart consumers and helper imports now reference the new paths.
Post-edit frontend `20261003T030519Z-17796` passed: 351 tests, zero
diagnostics, static build. Only import paths changed; formatter not rerun
(prior invocation denied). Chart request/interaction policies are unchanged
and remain Phase 12 work.
Progress/report group completed under `web/src/lib/progress/`: dashboards,
program UI/models, summaries, projections, check-ins, report series/colors
and their tests. User moved files; consumers, chart references and raw-route
navigation tests reference the new locations directly. Post-edit frontend
`20261003T030831Z-19966` passed: 351 tests, zero diagnostics, static build.
Only import paths changed; formatter not rerun (prior invocation denied).
Shared UI group completed under `web/src/lib/ui/`: header, add/navigation
menus, settings tabs, edit/delete presentation and keyboard helper/tests.
User moved files; consumers and moved tests use direct imports. Post-edit
frontend `20261003T030954Z-22027` passed: 351 tests, zero diagnostics,
static build. Only import paths changed; formatter not rerun (prior
invocation denied).
Food/portion/Library group completed under `web/src/lib/foods/`: search,
portions, label/custom inputs, Library/sharing and nutrition helpers/tests.
User moved files; internal dependencies and diary/recipe/route consumers
reference the owning feature directly. Post-edit frontend
`20261003T031251Z-23668` passed: 351 tests, zero diagnostics, static build.
Only import paths changed; formatter not rerun (prior invocation denied).
Diary group completed under `web/src/lib/diary/`: calendar/time UI,
queue, selection, transfers/recipe handoff and gesture helpers/tests.
User moved files; API/food/UI dependencies and route/report consumers now
reference their owners directly. Post-edit frontend
`20261003T031541Z-25179` passed: 351 tests, zero diagnostics, static build.
Only import paths changed; formatter not rerun (prior invocation denied).
Behavior and gesture consolidation remain separate later work.
Recipe group completed under `web/src/lib/recipes/`: review/copy UI,
source ingredient/reference, nutrition derivation and owner-scoped photo
drafts. User moved files; consumers, food dependencies and account cleanup
now reference the new paths directly. Post-edit frontend
`20261003T031802Z-26825` passed: 351 tests, zero diagnostics, static build.
Only import paths changed; formatter not rerun (prior invocation denied).
Remaining navigation/photo utilities and UI behavior tests now live under
`web/src/lib/ui/`. User moved files; photo consumers and raw app/tutorial
imports were updated. Post-edit frontend `20261003T032147Z-28513` passed:
351 tests, zero diagnostics, static build. Only import paths changed;
formatter not rerun (prior invocation denied).
UserSettings now lives in `web/src/lib/accounts/`, with direct Settings,
API and diary-preference imports. Post-edit frontend
`20261003T032306Z-29598` passed: 351 tests, zero diagnostics, static build.
Only import paths changed; formatter not rerun (prior invocation denied).
Weigh-in reminder consolidation accepted: unchanged `needsWeighIn` now lives
in `ui/navigation.ts`, its sole production consumer imports it there, and
behavior tests live in `ui/`. User deleted the old implementation and moved
the existing test. Post-deletion frontend `20261003T032448Z-30939` passed:
351 tests, zero diagnostics, static build. No date/reminder policy change.
Selection-scroll consolidation accepted: exact helper/formula moved into
`diary/diary-selection.ts`; route and existing positioning tests use that
owner. User deleted the shallow module. Post-deletion frontend
`20261003T034030Z-36352` passed: 351 tests, zero diagnostics, static build.
No gesture orchestration changed; formatter not rerun (prior denial).

Wire-type consolidation: `foods/portions.ts` owns Portion including optional
wire label metadata; foods/describe no longer redeclare it. `progress/weigh-ins.ts`
owns weigh-in records, kg trend records and WeightUnit. Weight pages, program
creation/dashboard, navigation and progress summaries import those types.
Chart value projections and workbook date/kg inputs remain distinct shapes.
Post-edit frontend `20261003T034244Z-37761` passed: 351 tests, zero diagnostics,
static build. No payload, conversion constant or calculation changes.
Remaining food-detail duplication is reserved for Phase 10.
Food helper consolidation accepted: barcode preference now belongs to
food-search beside its matching records; diary-time handoff now belongs to
food-replacement, its sole production consumer. User deleted obsolete modules
and moved the handoff test into foods. Post-deletion frontend
`20261003T034514Z-39095` passed: 351 tests, zero diagnostics, static build.
Conditional helper audit: food-time, nutrition, report-colors and replacement
have independent consumers across search, recipe/diary and report views;
retain these coherent boundaries. Food-search owns transport records and
barcode preference, not an unused forwarding wrapper. Selection-scroll and
weigh-in-reminder were folded into their sole owners. Tests remain behavior
tests of owning modules. View-selecting route wrappers remain unchanged.
Phase 9 acceptance still depends on Phase 10 food-detail and Phase 11 direct
fetch cleanup; this checkpoint does not claim those are complete.

### 9B. Feature directories

Suggested organization (adapt to actual dependencies):

```text
web/src/lib/
  diary/        # entries, queue, calendar, selection, gestures
  foods/        # search, portions, usage, custom foods, nutrition display
  recipes/      # drafts, provenance, import/review, ingredient editing
  progress/
    charts/     # chart math, view state, rendering
  accounts/     # authentication, owner cleanup, user/admin accounts
  ai/           # routing, credentials UI, diagnostics, logging
  data-transfer/# personal import, recovery review, export UI
  ui/           # genuinely shared navigation and presentation
```

- [x] Move one feature group per revision, colocating tests; update imports
      directly with no permanent re-export bridges.
- [x] Merge single-function modules into their feature module when they have
      no independent consumer (candidates: `barcode.ts`, `food-search.ts`,
      `diary-selection-scroll.ts`, `food-time.ts`, `nutrition.ts`,
      `report-colors.ts`, `weigh-in-reminder.ts`, `diary-add-link.ts`,
      `food-replacement.ts`). Keep their tests as behavior tests of the
      merged module.
- [x] Put wire types beside the owning feature (one `Portion`, one
      `TrendPoint`, one weight `Unit`, etc.) instead of per-route copies.
- [x] Keep route wrappers that genuinely select a view.

Acceptance: no `fetch(` outside `api.ts` and `auth.ts`; no duplicated wire
type definitions across routes; each feature's implementation and tests live
together.

## Phase 10 — Reviewed food/ingredient selection and recipe drafts

Addresses R6.

Starting implementation: foods/describe/recipe routes, `DiaryRecipeEdit.svelte`,
`IngredientCopy.svelte`, portion/nutrition helpers, recipe draft/photo storage
(`recipe-draft`, `recipe-described`, `recipe-from-diary` session keys written
from `describe`, `recipe`, `diary`, and `LibrarySection`).

- [x] One food-detail module: types, loading (portions and nutrients from the
      single detail response), stale-response protection, loading/error/retry,
      quantity validation, selected-mass calculation, replacement behavior.
- [x] Keep amount initialization explicit per flow (manual logging, describe,
      saved recipes, one-time edits); never overwrite reviewed amounts.
- [x] No unbounded global detail cache; if deduplicating in-flight reads,
      account for meal-time context, owner changes, and mutable definitions.
- [x] Share nutrient display definitions where presentation is identical.
      Failed requests are not empty nutrient profiles.
- [x] One draft/handoff module owns creation, validation, reading,
      consumption, and clearing for all three session keys, including
      malformed data; keep photos in IndexedDB with owner verification and
      account-switch cleanup.
- [x] Preserve yield/item yield, source text/mass, exported references,
      staging identity, saved recipe identity, and custom-copy retry identity.
- [x] Characterize browser recipe nutrition against Rust derivation with
      shared examples; do not add WASM.
- [x] Automated tests: late replacement responses, time-specific defaults,
      source preservation, missing macros, copy retries, draft round-trips,
      malformed drafts and navigation/private-owner cleanup policies.
- [ ] Browser interaction acceptance: real reload/navigation, copy retry UI
      and owner switching in flight. Pure policy tests are not browser checks.

Acceptance: no route reads or writes recipe draft session keys directly.

Phase 10 foundation: `foods/food-detail.ts` owns the complete wire response
and uncached loader. All detail reads now use it (search/macros, manual and
AI selection, recipe edit/copy/nutrition, custom-food seed, Library, diary
edit/queue). Explicit meal context retains local clock defaults; omission
retains latest-usage policy. Existing per-flow initialization/guards and
retry identity remain unchanged; Library pure inputs project transport types.
Loader tests cover encoding, context, fresh mutable reads and failed requests
remaining errors rather than empty profiles. Frontend
`20261003T034913Z-41560` passed: 354 tests, zero diagnostics, static build.
Structural checkpoint only: shared request lifecycle, repeated recipe detail
reads, selected-mass policy and draft ownership remain open. Formatter not
rerun (prior denial).
Manual detail selection now uses a request-local generation guard: repeated
selection of the same ID cannot publish an older response; clearing search
or destroying the component invalidates pending work, including stale errors.
Current failures still surface. This is a separately tested behavioral fix,
not a cache or default-amount change. Frontend `20261003T035202Z-42941`
passed: 355 tests, zero diagnostics, static build.
AI describe and saved-recipe ingredient selection now share weak-keyed,
component-local request ownership. Independent rows do not cancel each other;
new proposals, replacement and teardown invalidate obsolete work. Late
custom-copy selection cannot overwrite a newer reviewed measure. Saved recipe
masses and explicit meal defaults remain distinct. Tests cover independent
rows, per-row and whole-scope invalidation alongside repeated IDs and errors.
Frontend `20261003T040207Z-47911` passed: 356 tests, zero diagnostics,
static build. Draft ownership and remaining lifecycle/presentation work remain
open; no global detail cache or production/provider calls introduced.

Recipe handoff ownership: `recipes/recipe-handoff.ts` now owns all three
session keys and their read/write/consume/clear policies. Routes and Library
have no direct recipe session-key access. Valid drafts retain UI-specific
review fields, yield/item yield, source mass/text, exported references,
staging and IDB photo identity; legacy diary arrays remain readable. Malformed
metadata/dependencies are rejected and consumed handoffs clear both halves
before validation, preventing a half-pending retry. This malformed-data
hardening is explicit behavior, not silently characterized as a move. Photo
storage/owner verification and existing account-switch session clearing are
unchanged. Seven new tests cover round-trips, staged/legacy inputs, single
consumption, malformed metadata/dependencies and source mass. Frontend
`20261003T040733Z-50996` passed: 363 tests, zero diagnostics, static build.
Formatter not rerun (prior denial). Remaining Phase 10 items stay open.

Phase 10 arithmetic/presentation checkpoint: food-detail owns quantity
validation and explicitly named preview mass policies. Manual invalid-input
arithmetic, describe positive-quantity gating, saved mass fallback and
one-time direct-gram fallback retain their former results, including NaN and
missing portions; reviewed initialization stays in the flow, not a generic
reset. Nutrition owns identical four/six-macro display definitions.
Shared JSON examples now run against browser derivation and Rust core
through server tests, covering missing unknowns, later optional macros and
fractional yields. Numeric tolerances retain the existing divide/multiply
rounding distinction; incomplete recipes still save in Rust while the browser
requires four main macros to show totals. Frontend `20261003T041140Z-53046`
passed: 368 tests, zero diagnostics, static build. Backend
`20261003T041140Z-53047` passed, including shared examples. Rust formatted;
frontend formatter not rerun (prior denial). Request reuse remains next.

Recipe detail reuse: the mounted editor now shares only concurrent detail
reads with identical food/resolved meal context between portion and nutrient
consumers. No settled data or failures are cached; new reads observe edits,
failures remain retryable, and each component/owner has its own reader.
Nutrition does not depend on the added meal query; amount defaults still do.
Clock resolution is shared with food-time query encoding. Tests cover same
context reuse, differing/omitted contexts, settled refresh, failed retry and
independent owner readers. Frontend `20261003T041402Z-54476` passed:
370 tests, zero diagnostics, static build. Per-flow status/error wording and
initialization remain explicit UI responsibilities; replacement URL policy
stays in its independently consumed food-replacement owner. Do not introduce
a generic state framework merely to erase these deliberate boundaries.

Final display audit removed the remaining identical six-macro list from
recipe-reference; Describe's comparison now consumes foods/nutrition's
canonical recipe display directly. No alias/re-export or labels/units change.
A literal definition fixture pins all six keys/labels/units and the four-macro
prefix. Frontend `20261003T061340Z-67475` passed: 413 tests, zero diagnostics,
static build. Formatter not rerun (earlier denial).

Final handoff safety audit validates restored preview/control fields before
publishing ingredients: quantities, portion IDs/arrays/label flags, nutrient
arrays and nutrition visibility must have safe shapes. Malformed fields now
fail through the existing handoff error path rather than crashing derived
rendering. Both halves are still consumed together. Nullable legacy defaults,
finite in-progress zero/negative quantities and opaque extras/provenance
survive; positive-quantity action validation is unchanged. This is separately
tested behavioral hardening. Frontend `20261003T064604Z-78024` passed: 426
tests, zero diagnostics/static build. Both changed source/test files predate
the run's started_at (fd timestamp check); a same-second earlier run was not
counted as the final gate. Formatter not rerun (earlier denial).

Custom-copy identity now has a component-local reactive owner in
`recipes/ingredient-copy.svelte.ts`. A successful create retains its ID
through detail-read or parent-selection failure; retries read freshly without
repeating creation. Failed creation retries creation, and adjustment of an
existing conversion still writes on every attempt. The form's serial busy
state, disabled inputs, name/measure validation, original-reference/history
policy, selection and error wording remain its UI responsibility. No global
cache or automatic paid lookup/retry was added. Five synthetic transition
tests pin mutation/read/selection failure and form isolation. Frontend
`20261003T074526Z-6929` passed: 431 tests, zero diagnostics/static build;
source/test mtimes predate started_at. Formatter not rerun (prior denial).

Phase 10 ownership resolution: transport/request generations, quantities,
mass policies and concurrent-only reads share food-detail; copy retry state
has the cohesive owner above. Per-flow loading/status/error presentation and
reviewed initialization deliberately stay with their UI, and replacement URL
policy stays with food-replacement's independent consumers. Generic flow
state would erase these distinctions, not remove duplicated computation.
Automated implementation is covered; real-browser acceptance stays open.

## Phase 11 — Separate Settings and Administration

Addresses R5 and part of N9.

`routes/settings/+page.svelte` interprets all settings/admin pathnames, holds
AI, import, restore, and account state together, and issues five direct
`fetch` calls that bypass `api()` (and therefore its 401/password-change
handling).

- [x] Extract User, AI credentials, MacroFactor import, export, recovery, and
      reset views into their feature modules; routes select views.
- [x] Ordinary settings must not fetch administrator AI metadata.
- [x] Route all requests through `api()` (with `FormData` support). Preserve
      plain-text validation messages, structured details, no-store, cookies,
      and destructive-operation confirmations. Keep auth transport distinct
      where needed to avoid refresh loops.
- [x] Keep the MacroFactor preview's workbook bytes out of deep reactive state
      (`$state.raw` or a non-reactive variable) until Phase 7 removes the
      round-trip.
- [ ] Tests: ordinary/admin navigation, unauthorized responses, session expiry
      during import/recovery/reset, required password replacement,
      previews/conflicts, credential operations, destructive confirmations.

Acceptance: each settings view loads only its own state; no direct `fetch`.

Phase 11 first extraction: `ai/AiCredentials.svelte` owns credential,
selection/routing and diagnostic UI/state. The route mounts it only for an
administrator viewing AI; personal/import/export/recovery/settings views no
longer eagerly request AI metadata even for administrators. Credentials,
confirmation wording, model checks and mutation reloads are unchanged.
SSR test covers credential presentation and absence of render-time requests;
existing administrator navigation and AI routing/logging tests remain green.
Frontend `20261003T041629Z-55752` passed: 371 tests, zero errors,
one unused `td input` CSS warning, static build. The unused selector is
removed in the following structural cleanup; this gate was not warning-free. Structural ownership plus planned narrowing of metadata loading;
other Settings extracts and direct-fetch correction remain next. No formatter
rerun (prior denial), dependency install or provider calls.

MacroFactor view extraction: `data-transfer/MacroFactorImport.svelte` owns
file selection, device-zone fallback, preview pagination/editing, confirmation
and result state. Personal JSON import remains an independent sibling view.
Raw workbook bytes were already removed in Phase 7; only the staged ID is
reactive. Reset/import state is no longer shared across views. Existing
review labels, limits, row edits and confirmation payload remain intact.
The unused AI table selector noted above is removed. Frontend
`20261003T041849Z-57531` passed: 372 tests, zero diagnostics, static build.
SSR import test makes no request or import on rendering. Recovery/export/
reset ownership and auth-aware transport remain next; formatter not rerun
(prior denial).

Recovery/export/reset extraction: data-transfer now owns each view and its
state; `settings/+page.svelte` selects views/navigation only (about 70 lines).
Recovery retains `$state.raw` backup data, conflict choices and RESTORE
confirmation; reset retains RESET confirmation and catalogue-preservation
wording. Export retains distinct portable/recovery/CSV identities and direct
download links. No transport changes in this structural checkpoint.
SSR behavior tests exercise real route selection under ordinary/admin accounts,
legacy Settings admin paths, denied views, personal import and distinct
formats. These tests do not substitute for browser interactions. Frontend
`20261003T042129Z-58859` passed: 382 tests, zero diagnostics, static build.
No files needed moving/deleting; formatter not rerun (prior denial).

Phase 11 transport correction: all five preview/confirm/recovery/reset calls
now use `api()`, with same-origin cookies, no-store, structured and plain-text
failures, auth-expiry/password-change notifications and 204 reset handling.
Multipart preview passes FormData directly, without a JSON header. Existing
RESTORE/RESET prompt gates are unchanged; auth keeps its distinct transport
to avoid refresh loops. Twelve new transport regressions cover all five
paths, multipart identity/headers, plain-text recovery validation and reset
success. Frontend `20261003T042330Z-59833` passed: 394 tests, zero diagnostics,
static build. Audit: `fetch(` occurs only in api.ts and accounts/auth.ts.
Browser confirmation/conflict/session-interaction acceptance remains Phase 15,
not implied by SSR and transport tests. Formatter not rerun (prior denial).

## Phase 12 — Chart interaction and report policy

Addresses the chart half of R8 and the frontend half of N1.

- [x] Load program spans once per report page and pass them to charts;
      `TimeChart` no longer fetches `/programs` itself (today each chart without
      a `programs` prop issues its own request).
- [x] Move report visit/default policy out of generic chart rendering.
- [x] Concentrate range/end selection, linked windows, navigation, pan/zoom,
      and gesture lifecycle in one chart interaction module (`.svelte.ts`),
      tested without the full route.
- [x] Keep axis/line/tooltip/window math modules that have leverage; keep SVG
      rendering in the component, without many shallow markup modules.
- [x] Preserve program bounds, report visit retention, All time versus 3M
      defaults, gaps, carried dotted lines, bands, isolated markers, zero line,
      and tooltips.
- [x] Automated controller tests: pointer cancel/release, pinch, wheel
      anchoring, navigation, synchronized windows, resize, fixed axes and
      report/program visit/default policies.
- [ ] Browser adapters/acceptance: pointer capture, keyboard and responsive
      behavior. Command tests do not validate DOM geometry or a real device.

Acceptance: one `/programs` request per report page load; rendering does not
know how the report was loaded.

Phase 12 program ownership: TimeChart accepts program spans/errors and has
no data requests. Weight/Expenditure reuse one loaded timeline for current
program selection and chart spans; balance/macros load one timeline per page,
including all linked macro charts. Progress already owns one list; program
dashboards already supply their single summary. Standalone check-in/program
summary callers keep date-only loading intentionally. Tests cover one shared
list/current-detail sequence, explicit empty timeline and a static renderer
restriction against requests. Frontend `20261003T042734Z-61531` passed:
396 tests, zero diagnostics, static build. This is request ownership only;
report defaults/visit and gesture extraction remain next. No global cache.

Chart visit/default policy now belongs to report callers and their existing
layout visit owner. Reports supply retained session plus 3M; program dashboards
explicitly supply All time. TimeChart has no route/context knowledge and
captures caller-selected initialization once. Its behaviorally tested view
initializer lives in chart-interaction.svelte.ts; former spelling assertions
are replaced by default/retention tests, keeping static no-storage/no-routing
restrictions. Program end-date clamping and linked-window handoff are unchanged.
Frontend `20261003T043121Z-63142` passed: 398 tests, zero diagnostics,
static build. Interaction orchestration remains next; no formatter rerun.

Chart interaction extraction: chart-interaction.svelte.ts owns reactive
range/end/window/offset, hover/fixed-axis state, linked-window synchronization,
navigation, pointer/pinch lifecycle and anchored zoom. Bounds/viewport width
are live explicit inputs; rendering retains SVG geometry, capture, resize
observer and keyboard event adapters. Teardown cancels local gestures before
observer/listener cleanup. Existing day-number math, pointer rebasing, tiny
pinch threshold, All time/3M policy and end-date clamping are retained.
Fourteen new command-sequence tests cover bounds/dates, centered range resize,
linked windows, navigation, pan/release/cancel, pinch/rebase, wheel anchoring,
no-op hover, fixed axes, end-date preservation and resized geometry.
Frontend `20261003T044006Z-75895` passed: 412 tests, zero diagnostics,
static build. SVG gaps/bands/markers/zero/tooltips retain their existing tests.
Real-browser pointer capture, keyboard and responsive checks remain open;
command tests are not claimed as real-device acceptance. No formatter rerun.

## Phase 13 — Diary selection and gesture lifecycle (optional, last)

Highest risk relative to code removed; requires real-device validation. Do it
only after Phases 0–12 and only when phone testing is available.

Execution decision: evaluated, deliberately deferred. Real-phone validation
is unavailable overnight; restructuring this choreography now would violate
the phase's entry condition. Existing diary owners and behavior are retained.
This is an evidence-based reason to keep the current code, not a claim that
the optional implementation or manual checks below are complete.

- [ ] One owner of selection/anchor, held gesture, click suppression, drag
      cancellation, and selection-actions visibility.
- [ ] Separate interaction orchestration from transfer/logging operations;
      preserve ordering around `tick`, row replacement, and async reloads.
- [ ] Preserve native pre-threshold scrolling, same-finger hold-and-drag,
      cancellation, stationary-release actions, mouse dragging, keyboard Move,
      swipe navigation, sticky overview state, scroll preservation, and
      reduced motion.
- [ ] Tests: full sequences including move away/back, rerender during hold,
      selected-hour toggles, canceled transfers, date changes, stale loads.
- [ ] Manual checks on a real phone plus mouse/keyboard; synthetic pointer
      tests alone do not validate iPhone behavior.

Acceptance: less state choreography in the diary route with identical
interaction sequences and logging/copy semantics.

## Phase 14 — Documentation and remaining tooling

Documentation also changes inline with each phase.

- [x] ADR 0001: current SQLite implementation is `rusqlite`, not `sqlx`;
      preserve historical rationale.
- [x] ADR 0006: administration and payload-log browsing/toggling require
      enabled administrator sessions.
- [x] Align Settings versus Administration wording across `CONTEXT.md`,
      `plan.md`, authentication, backups, and AI docs.
- [x] Remove trend-comparison instructions; label retained accuracy figures
      as historical.
- [x] Document the date policy table from Phase 3D as implemented.
- [x] Update the architecture/path map; document the catalogue command.
- [x] Review `plan-ui-redesign.md` and other plans for misleading status
      claims; mark historical descriptions explicitly.
- [x] Review glossary labels; keep pending passkeys, offline work, and
      calibration limitations.
- [x] Record load-bearing policy changes (date policy, workbook staging) as
      ADR amendments; file moves alone need no ADR.
- [x] Confirm `web/package.json` and `web/yarn.lock` are the sole JS
      manifest/lockfile; audit build scripts, editor/agent config, and docs for
      root package assumptions. Confirm root `.yarn/` and `node_modules/` are
      local artifacts before proposing cleanup; never delete them blindly.
- [x] Ensure `crates/server/build.rs` tracks the frontend inputs actually used
      (including web-local formatter/config files if relevant); plain Rust
      tests still need no Node.
- [ ] Validate a clean web install/check/build from `web/` (with approval for
      installation). If blocked by network policy, report that rather than
      claiming validation.

Phase 14 checkpoint: current path/format/storage ownership is recorded in
`docs/simplification-inventory.md`; date policy in `docs/report-date-policy.md`.
ADRs 0005/0008 record the approved date/staging semantics. Administration
wording is corrected in context, plan, auth and backup docs. UI redesign
findings/status are explicitly historical, not a claim of visual acceptance.
Passkeys/offline work and model/calibration limitations remain pending.

Cargo now watches web/.yarnrc.yml and starts Corepack inside web/, selecting
its pinned Yarn instead of global Yarn 1 at the package-less root. It still
requires existing dependencies and never installs them. Native backend
`20261003T054427Z-57547` passed after final build-script edits: 35 core,
82 db, 25 import (15 ignored), 3 CLI, 202 server, doc suites; upstream
proc-macro-error2 future-compatibility warning remains. Frontend unchanged:
`20261003T044006Z-75895`, 412 tests, zero diagnostics/static build.
Rust formatting succeeded; frontend formatter was not rerun (prior denial).

Embedded retry initially encountered shared-target LLVM I/O failure. Isolated
`cargo test -j 2 --target-dir /tmp/tracker-embedded-web -p tracker-server
--features web serves_embedded_web_and_rejects_unknown_api_paths` compiled
dependencies, then failed before testing because the shared web dependency
tree lacks @rollup/rollup-linux-arm64-gnu. No embedded test ran; clean web
relink/install needs approval and was not attempted. Prefer isolated Cargo
targets for sandbox feature checks, not the host watcher's build directory.
Root JS manifests/locks/node_modules remain absent; existing tracked root
Yarn platform config and ignored install-state metadata were left untouched.
No filesystem moves/deletions, installs, live calls or production changes.

## Phase 15 — Final regression and completion review

- [ ] Fresh completed watcher runs after the final edits; run uncovered suites
      explicitly, including `--features web`.
- [x] Rehearse synthetic personal export/import, same-owner recovery, and
      fresh-database restore, including recipe provenance and program history.
- [x] Check authenticated owner isolation and admin permissions through the
      real auth layer after all moves.
- [ ] Real-browser smoke checks: search/describe/recipe handoff, diary queue
      and retry, Settings/Admin, chart navigation, touch/keyboard diary actions.
      Record device checks still outstanding.
- [x] Review revision diffs for accidental schema/model/HTTP-contract changes;
      root JS manifest/lock/node_modules deletions remain. The pre-existing
      tracked root Yarn platform config is explicitly retained, not deleted.
- [x] Update this plan's checkboxes and summarize retained duplication,
      deferred work, approved behavioral corrections, and test evidence. Do not
      imply calibration or live-provider validation.

### Final unattended checkpoint

Implementation/automated resolutions for Phases 1–12 are recorded above.
Fresh final-source gates: frontend `20261003T074526Z-6929` (431 tests, zero
diagnostics, static build); backend `20261003T065634Z-81697` (35 core, 82 db,
25 import with 15 ignored, 3 CLI, 204 server and doc suites). Source/test
mtime checks establish starts after edits. Final reconciliation edits are
documentation-only. No `corepack yarn test` or duplicate watched suite was run.

Synthetic regressions include portable cross-owner dependency/identity merge,
same-owner backup/reset/restore, fresh-database disaster restore and refusal
to publish partial files, provenance/serving evidence/hidden variants, program
history/prior/target preservation, rollback and large restores. Real auth
fixtures cover concurrent-owner reads/writes/foreign IDs/portable imports,
non-admin AI denial, temporary-password restrictions, scoped administrator
export/recovery, origin/password checks and last-admin protection. These are
automated fixture rehearsals, not production recovery or browser acceptance.

Audit: ordinary fetch stays only in api.ts; auth retains its distinct helper.
All recipe session-key reads/writes live in recipe-handoff. Production feature
SQL/wildcard imports are removed except documented format/identity owners;
remaining matched SQL/imports are cfg(test) fixtures/coverage checks. Schema
and model constants are unchanged. Temporary CSV comparison remains frozen
test-only evidence; production imports use borrowed readers/direct reviewed
persistence. Changes were reviewed as small revisions, not a schema rewrite.

Deliberately retained boundaries: model versus display intake and fallback/
rounding policies, CLI versus reviewed-row identity, independent import
transactions, recovery versus portable/maintenance/access formats, immutable
snapshots/tombstones and program history. UI owns flow-specific initialization,
status/error wording and confirmation; food-detail/copy/handoff and chart
controllers own shared computation/lifecycles. Math/presentation helpers with
independent consumers remain. No process-wide detail/report cache or aggregate
Progress endpoint was added; optional diary restructuring is deferred.

Behavioral corrections/hardening are explicitly recorded: verified classifier
ownership/missing identity rejection, approved phone-local report/check-in
boundaries, approved workbook staging-ID contract, stale selection rejection,
safe malformed handoff handling and common auth/error transport for data
mutations. No calibration/model tuning, live-provider validation or production
data/credential/scheduler changes are implied.

**Open gates, not passes:** exact watcher launch commands; clean web-local
install/check/build (approval needed); embedded-web regression (sandbox lacks
Linux ARM Rollup); Settings/Admin destructive/conflict/session interactions;
browser search/describe/recipe/queue/retry, account-switch/reload, chart
pointer/keyboard/responsive and phone/mouse/keyboard diary checks. Phase 13's
phone prerequisite is unmet. No required source file moves/deletions remain.
No installs or cleanup of existing user platform config/artifacts was done.

## User acceptance follow-ups

User reports overall behavior retained, with describe-to-recipe more
consistent. New reports/requests are tracked separately from simplification:
- [x] Scope portable recovery-only imports to tests (production unused-import
      warnings): native watcher `20261003T160548Z-62947` passes including
      204 server tests; changed files predate its start; cargo fmt passes.
- [x] Empty-hour drop lists reserve a 44px-equivalent height; hit-testing follows
      the pointer instead of a tall row's center. Stable logged occupancy avoids
      zero-macro/header flicker during shadow previews. Mobile hour headers use
      small time/dashed separator/plus, with no empty macros; add hit areas remain
      44px-equivalent. Frontend `20261003T162432Z-71154` passes 433 tests,
      zero diagnostics/static build; changed sources predate start.
- [ ] Repeat empty-hour drops and edge scrolling on desktop/mobile. Node policy
      and source/layout guards are not real-browser interaction acceptance.
- [x] Separate personal JSON import and own-account backup recovery in Import;
      ordinary verified owners can preview/restore their own backups, never
      another owner. Keep portable importer compatibility while relabeling its
      file control. Real-auth fixture covers foreign-owner/origin denial,
      preview/no-write, unresolved rollback, reviewed replace and access
      preservation. Frontend `20261003T163406Z-75361` passes 433 tests;
      backend `20261003T163406Z-75354` passes 205 server tests/default suites.
      These later runs also gate diary tests after their last same-second edit.
- [x] Administrator-targeted recovery reuses RecoveryImport with explicit
      account/password selection. Target/file changes clear review decisions;
      controls freeze during requests, and confirmation names the target.
      Preview/apply use dedicated admin paths and reauthenticate under the
      existing write transaction. Shared merge engine preserves ordinary
      validation/commit boundaries; errors propagate to rollback.
      Real-auth fixture covers ordinary/missing-origin/wrong-password denial,
      missing/mismatched target, non-writing preview, unresolved conflicts,
      demotion after preview, explicit confirmation, successful scoped restore,
      preserved access and late SQL failure rolling back earlier preferences.
      Backend `20261003T165453Z-84182` passes 206 server tests/default suites;
      frontend `20261003T165233Z-83039` passes 438 tests/zero diagnostics/build.
      All edited source/test mtimes predate relevant starts; later edits are docs.
- [ ] User acceptance of own/admin recovery UI, target change invalidation and
      conflict choices. Original owner must match target; copying to a different
      owner remains portable import. No production restore was performed.
- [x] Embedded web builds after user relink with explicit glibc support.
      Feature-only application test had a stale private WebAssets reference;
      it now discovers hashed scanner WASM through a test-only hosting probe.
      Isolated `--features web` embedded route test passes (HTML fallback,
      WASM MIME/immutable caching, unknown API rejection); native watcher
      evidence is recorded in the revision. No production asset API widened.
- [x] User confirms desktop/mobile empty-hour dragging and own-account backup
      recovery. Follow-up: reduce mobile gaps and expose diary visibility toggle.
- [x] Mobile empty headers/drop lists now share one grid row; the real 44px
      drop rectangle and add control remain, without a second blank row.
      Diary has a shared desktop/mobile show/hide button persisting the saved
      range's visibility. Button waits for preferences and blocks during
      save/transfer/drag. PUT preferences supports omitted weight_unit for
      atomic visibility-only updates; GET payload and legacy writes remain.
      Regression verifies units/week/range/other owner preservation and bad
      explicit units cannot partially update visibility. Default backend
      `20261003T172413Z-95785` passes 207 server tests; frontend
      `20261003T173913Z-1341` passes 440 tests/zero diagnostics/build after
      final diary edits. Both targeted embedded feature tests also pass.
- [x] User confirms compact hours/toggle work; incoming mobile drag preview
      exposed grid stretching: empty header centered itself in the taller
      shadow-entry row. Pin empty header align-self to start, preserving compact
      idle/drop geometry, placeholder spacing, occupied-hour behavior and move
      payloads. Source/layout regression and frontend watcher
      `20261004T042910Z-98976` pass (440 tests, zero diagnostics/build);
      both edited files predate start. This is not browser rendering evidence.
- [x] Source-hour drag compaction follows preview occupancy and actual zone
      leave/re-entry, not selection or the initial stationary shadow. Hide a
      fallback shadow's reserved space only while outside; retain its identity
      for outside-drop recovery, and skip morph/settle to that hidden node.
      Empty zones override the library's origin min-height lock with the same
      2.75rem drop floor. Remaining real foods keep their hour expanded; returning
      expands it again. Incoming empty-hour header alignment stays intact.
      Tests cover hold/in-hour previews, leave/re-entry, fallback identity,
      remaining foods, restoration/reset policy and immutable saved rows.
      Frontend watcher `20261004T051724Z-16281` passes 442 tests, zero
      diagnostics and static build after all four edited source/test files.
      Browser boundary/re-entry/settle acceptance remains open.
- [ ] Repeat source collapse after boundary exit, stationary hold/in-hour
      movement, re-entry, outside release/cancel and incoming preview alignment
      on mobile. Confirm compact drops and visibility persistence after
      reload/settings navigation; source/layout guards are not browser checks.
- [x] Last-enabled-administrator demote/disable/delete-access controls are
      disabled with explanations. Pure view policy distinguishes disabled
      administrators and ordinary accounts. Existing transaction protection
      also rejects access deletion; its regression explicitly retains account,
      role and usable session across all three refusals.
      Frontend `20261003T174650Z-4199` passes 440 tests/zero diagnostics/build;
      backend `20261003T175037Z-6292` passes 207 server tests/default suites,
      both after final relevant source/test edits. No active-session policy
      change is assumed pending clarification.
- [x] User clarified “active” means the account performing administration,
      not every account with a valid login. UI and verified-server transaction
      now refuse self-disable and self-access deletion even with a second admin.
      Last-enabled-admin precedence/invariant remains; self-demotion is allowed
      only when another enabled admin exists. Other signed-in users remain
      disableable, with sessions revoked. No personal records are erased.
      Real-auth regression verifies two-admin self-removal refusals preserve
      account/data/roles/sessions and another user's disable still revokes login.
      Backend `20261004T054014Z-24633` passes 208 server tests/default suites;
      frontend `20261004T054130Z-25095` passes 443 tests/zero diagnostics/build,
      both started after final relevant source/test mtimes. Browser control
      verification remains a manual acceptance check.

## Measurable completion criteria

The work is complete when every finding above has an implemented resolution
or an evidence-based reason to keep specific code, and:

- `main.rs` is entry point and route composition only (under ~150 lines
  outside tests).
- `causal_trend_weights` has one server call site; same-day weight averaging
  and the EWMA constant each have one definition.
- No server-clock date variants remain; one function owns the fallback, and
  the date policy table is documented and tested.
- Query-count tests show `/diary/balance` and `/summary/today` do not repeat
  inference per day, and history evidence loads in bounded queries.
- One `/programs` request per report page load.
- No `conn.execute`/`query_row`/`prepare` in server feature modules other than
  the documented format/identity exceptions (`restore`, `maintenance`,
  `auth`, `personal_export`); synthetic test SQL is not production SQL.
- No `use super::*` in production server feature modules; local test-module
  imports remain conventional, not feature dependency bridges.
- Each wrapper chain in Phase 5 has one entry point per operation; no db
  function takes more than one positional boolean.
- One OFF nutrient table and normalizer; no CSV re-serialization or temporary
  files in MacroFactor import; CLI and web share workbook ordering.
- A schema-coverage test classifies every personal table for export, restore,
  and reset.
- No `fetch(` outside `api.ts`/`auth.ts`; no direct recipe-draft session
  access outside the draft module; no duplicated wire types across routes.
- No code path deletes files under `data/`; catalogue loading has a real
  command.
- Documentation and web-local tooling match the repository.
- Domain invariants are protected by passing tests and recorded manual checks,
  not assumed from smaller files.
