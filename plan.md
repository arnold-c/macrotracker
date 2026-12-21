# Plan

Self-hosted MacroFactor replacement. Glossary in `CONTEXT.md`;
decisions in `docs/adr/`.

## Requirements

- Log foods by **search**, **barcode scan**, **AI describe** (text or
  voice) and from **recipes**; entries are timestamped (no fixed meals).
- Log by **named portion** ("1 medium banana"), not only grams.
- **Label scan** creates a custom food when a barcode is unknown, and
  attaches that barcode for next time.
- Track all nutrients on US and Canadian Nutrition Facts labels.
- Daily **weigh-ins**; **trend weight**; estimated **expenditure**.
- **Goals** with a weekly **check-in** that updates targets.
- **Charts**: weight/trend, intake vs. target, expenditure, macros.
- **CSV import** of MacroFactor history (weights, food log).
- **Recipe import** from URLs and cookbook photos (later).
- **Profile** (sex, birth date, height, activity) editable at any time.
- kg by default; lb as a preference.
- Days follow the phone's local date and time zone (midnight boundary).
- Web app first (mobile-first, installable), over Tailscale HTTPS.
- Multiple password accounts and independent food/recipe sharing; passkeys later.
- Tauri apps for macOS and Android (iOS and iPhone widgets later) over
  the hosted web app; opt-in offline logging later (ADR 0011,
  `plan-tauri.md`).

Out of scope for now: quick add, exercise tracking, social features.

## Architecture

```
Cargo.toml            workspace
crates/core/          pure domain (no I/O): units, nutrients, portions,
                      recipes, trend weight, expenditure, targets
crates/db/            SQLite schema, migrations, queries (rusqlite)
crates/server/        axum HTTP API, AI adapters, serves web/build
crates/import/        CLI: USDA FDC, CNF, MacroFactor CSV importers
web/                  SvelteKit + TypeScript, adapter-static
apps/tauri/           Tauri 2 shell (own Cargo workspace); later
                      WidgetKit extension
site/                 public guide website (static, Cloudflare Workers)
data/                 raw downloads and exports (gitignored)
```

- **Server**: axum, tokio, serde, rust-embed for the built frontend,
  reqwest for Open Food Facts and AI. Run
  `corepack yarn install` once from `web/`, then `cargo run-web` builds
  the UI when its sources change, embeds it and serves it on
  `127.0.0.1:3001` using `data/spike.sqlite`. The alias launches the
  built server via `pass-cli run --env-file .env/server.env`; no secret
  is supplied to Cargo or its build scripts. These local defaults and
  the alias live in `.cargo/config.toml`; set `TRACKER_DATABASE`
  or `TRACKER_LISTEN` in your shell to override them. `data/spike.sqlite`
  must already exist (or point to another database). Plain `cargo test`
  does not require Node or a UI build; `cargo test -p tracker-server
  --features web` also builds and tests embedded routes.
- **Database**: rusqlite (bundled SQLite with FTS5) in a shared `db`
  crate used by both the server and the importers; the server calls it
  via `spawn_blocking`. One SQLite binding only, since `sqlx` and
  `rusqlite` would each link their own `libsqlite3-sys`. Migrations are
  plain SQL tracked with `PRAGMA user_version`.
- **Releases**: each `v<version>` GitHub release carries the server
  binaries (macOS, Linux), the macOS `.dmg` and the Android APK; the
  `arnold-c/homebrew-tap` tap has the `macro-tracker-server` formula and
  `macro-tracker` cask (`docs/releases.md`).
- **Hosting**: one binary + one SQLite file on the Mac mini, behind
  same-host Caddy HTTPS with Tailnet-only ingress. A Cloudflare DNS-only A
  record points the app subdomain at the Mac mini's reserved Tailscale IP.
  Browser login uses the app's own password/session identity, not Tailscale
  headers. Single-account setup and required environment variables are in
  `docs/authentication.md`; multiple password users and administrators are
  supported, with direct independent Library sharing (`docs/sharing.md`);
  passkeys remain planned.
- **Frontend ownership**: implementations/tests are colocated under
  `web/src/lib/{diary,foods,recipes,progress,accounts,ai,data-transfer,ui}/`.
  Settings routes select feature views; food detail and recipe handoffs have
  shared owners, and report pages supply programs/visit policy to charts.
  See `docs/simplification-inventory.md` and `docs/report-date-policy.md`.
- **Frontend**: SvelteKit, mobile-first; barcode scanning via
  `zxing-wasm` (Safari lacks `BarcodeDetector`); Tauri's barcode
  plugin replaces it in the Android and iOS apps.
- **AI** (ADR 0006): user-supplied key for OpenAI, Anthropic, Gemini or
  OpenRouter, held in server config. One `AiProvider` interface with
  OpenAI-compatible, Anthropic and Gemini adapters (evaluate the
  `genai` crate before writing our own). The LLM gets read-only tools
  (`search_foods`, `get_portions`) and returns structured proposals;
  diary/label/URL-photo proposals require confirmation. Batch workbook
  recipe reconstruction saves ingredients asynchronously for later Library
  review while preserving exported nutrition (ADR 0008). Label scan and cookbook
  photos use image input with a JSON schema.
- **Recipe import from URL**: parse schema.org `Recipe` JSON-LD first
  (most recipe sites have it, no AI needed); fall back to the LLM.
  Ingredients are then matched like AI describe.
- **Voice**: start with iOS keyboard dictation into the describe box
  (no extra work); consider on-device/server speech-to-text later.
- **Widgets**: a compact `GET /api/v1/summary/today` endpoint that a
  WidgetKit extension can read.

## Food data

| Source | Use | Notes |
| --- | --- | --- |
| CNF 2026 | Canadian generic foods | Has measures ("1 medium") |
| USDA FDC Foundation, SR Legacy, FNDDS | Generic foods | Have `food_portion` rows |
| USDA FDC Branded | Barcodes, packaged foods | US-centric; label serving text |
| Open Food Facts | Barcode misses | Live lookup, cached; custom User-Agent, rate-limited |
| Custom / label scan | Everything else | User reviewed |

- Barcodes normalised to GTIN-14 (zero-padded) for matching.
- Search ranking: recent/frequent → custom → CNF → USDA generic →
  branded.
- Default portion: last used → label serving → typical named portion →
  direct grams. Manual diary additions also restore the last quantity. Countable servings are pills; bare masses collapse into
  `g` and `oz` pills with direct amount inputs. Measured liquid foods
  can also offer a direct `mL` pill. Existing 100 g logs remain editable.

## Expenditure model (first version)

- **Trend weight**: the online filter's latent tissue-weight estimate
  within each program, shared by the weight chart, today's summary,
  expenditure and check-ins. If inference cannot be seeded, the weight
  chart uses a causal measured-day EWMA (alpha 0.1) as a fallback. Future
  weigh-ins never rewrite earlier chart points.
- **Expenditure (experimental)**: normal prior over kcal/day, seeded
  by Mifflin–St Jeor × activity (default standard deviation 20% of the
  mean), editable and frozen when starting a program. A new program
  starts a fresh filter only from its start date; earlier programs and
  estimates remain in history. Main reports combine independent program
  intervals. A default maintenance program covers data before the first
  explicit program (or through today if none exists). Its formula prior
  is frozen when profile and weigh-in data first allow inference.
  Check-ins use the applicable program's posterior mean. A linear-Gaussian Kalman filter tracks tissue mass, short-term
  water fluctuation and daily expenditure. Tissue mass changes by
  `(logged intake − expenditure) / 7700`; water is AR(1); expenditure
  is a random walk. Scale weights observe tissue + water + noise.
  A day with complete intake and measured weight counts as one point;
  expenditure is updated after at least 10 such days in the last 14.
  Missing intake is unknown rather than zero; without joint evidence
  expenditure carries forward and uncertainty widens. The chart shows
  nested 50% and 80% credible bands. Process and observation noise are
  **provisional and not calibrated**; neither band is a validated
  probability statement. No MCMC step; the MacroFactor daily reference
  remains independent of the filter.
- **Missing data**: unlogged days are excluded from intake, never zero.
- Historical validation (not a calibration claim): the removed interpolated
  EWMA differed from MacroFactor by
  ~0.0096 kg MAE over 741 overlapping days. The old rolling-window
  expenditure differed by ~172 kcal/day MAE over 375 overlapping days.
  The new latent filter differs by ~269 kcal/day MAE on 227 update days
  in the XLSX test with a 2400 ± 480 kcal/day prior. Compare matched
  dates to assess changes. MacroFactor expenditure is itself an estimate,
  not truth; validate interval coverage using held-out raw weigh-ins
  (posterior predictive checks) before relying on targets.

## Weekly targets

On the preferred week-start day (phone's local date):
`calories = expenditure + goal_rate × 7700 / 7`.
Each week's check-in targets are stored as history. Without a saved
check-in for the day's program, its inferred expenditure and goal supply
diary targets; the default program uses maintenance.

Default macro strategy for fat loss while resistance training (all
configurable):

- **Protein**: 1.5 g/kg of trend weight (user's choice; research range
  for fat loss while training is roughly 1.6–2.2).
- **Fat**: 0.8 g/kg, never below 20 % of calories.
- **Carbs**: the remaining calories.
- **Fibre**: 14 g per 1000 kcal (guidance only).

## Milestones

### 0. Spikes (answer the risky questions first)
- [x] Scaffold Rust workspace (`core`, `server`, `import`).
- [x] Scaffold SvelteKit app (static adapter, typecheck and build).
- [x] Import CNF + USDA FDC into SQLite with FTS5; check search and
      portions for banana, eggs, sourdough, a protein bar (see
      "Food data spike" below).
- [x] Barcode lookup for a few Canadian products: USDA branded vs. OFF
      (see "Barcode spike" below).
- [x] Scanner page working on iPhone Safari via `tailscale serve`
      (confirmed by the user).
- [x] Inspect the MacroFactor food-log CSV (see below).
- [x] Inspect the MacroFactor `.xlsx` (see below).
- [ ] Label-scan spike with a vision model on 3 Canadian labels.

### 1. Core domain (pure, fully tested)
- [x] Units (kg/lb, g/oz/mL), nutrient registry, portion math.
- [x] Recipe derivation from ingredients and yield.
- [ ] Trend weight, expenditure, weekly targets (shared latent weight,
      Gaussian filter, 50% and 80% bands, goal reset and Monday check-in
      wired up; validate and calibrate the model).

### 2. Server and schema
- [x] Password login preserves the original owner ID; Argon2id,
      persistent HttpOnly HTTPS session cookies, mandatory temporary-password
      replacement, profile username/password changes, logout and admin-only AI settings.
      Host-local administrator password recovery revokes all sessions;
      scheduled JSON backup commands and fresh-database disaster restore are
      available. Deployment: `docs/authentication.md`; scheduling/recovery:
      `docs/backups.md`. Live-browser/scheduler validation remains manual.
- [x] Migrations: users, preferences, nutrients, foods, portions,
      barcodes, log entries, weigh-ins, recipes, goals, targets.
- [x] API: search, barcode lookup with rate-limited, cached live OFF
      fallback, log create/list/edit amount/delete, weigh-ins,
      summaries, profile, preferences and check-ins.

### 3. Web app MVP
- [x] Diary (timestamped entries, daily totals vs. targets and
      completeness; food deletion).
- [x] Search + scan + portion picker with remembered default. Camera
      scanner confirmed working in Brave on iPhone; gram entry, macro
      preview, and user-corrected barcode override are supported.
- [x] Weigh-in entry; weight/trend and expenditure charts (data-only
      expenditure estimate remains experimental; missing intake is not
      plotted as zero).

### 4. Custom foods and label scan
- [x] View diary-imported foods in Library and explicitly convert them in
      place to custom foods, removing the import source while preserving
      nutrition, servings, dependencies and diary history. Library checkboxes
      expose sticky bulk convert/delete/ignore actions; every item displays
      diary-use count and last-used local date. A per-item Circle X also
      ignores that food without requiring selection, with an Ignore label.
      Saving imported-food edits also promotes the existing item to custom;
      cancelling or failed saves do not change its source. Ignored foods move
      into a collapsed blue Ignored items section above the main list, retaining
      their details and actions; search filters both active and ignored items.
      Undo Ignore uses a circled backwards arrow and restores individual or
      selected ignored foods without clearing unrelated search exclusions.
- [x] Custom food form (all registry label fields, measured serving and
      equivalent portions, optional barcode; per-serving nutrients scaled
      using measured g/oz mass). Serving and equivalents each have only an
      amount and a unit/label (with custom labels); all equivalents describe
      the same serving. Multiple-item custom labels also derive a single-item
      diary portion (19 chips = 50 g → 1 chip = 50/19 g), keeping the original
      serving and proportional nutrition for arbitrary item counts.
      Paired mass and volume amounts yield metric
      tsp/tbsp/cup/mL portions without assuming liquid density. Existing barcode matches can seed a corrected food,
      which becomes the user's preferred future scan match.
- [x] Label scan → reviewed custom food → barcode attached (photo draft in
      custom-food form; live-provider testing on Canadian labels pending).
- [x] Typed/keyboard-dictated Nutrition Facts → AI fills matching nutrient
      fields in the custom-food form using the label-parsing task/fallback.
      Preserve unmentioned fields and serving measures; review before saving.
      Live-provider dictation testing pending.

### 5. AI describe
- [x] Text describe → catalogue-matched proposals → review portions and
      quantities → confirm → log entries. Explicit leading mass amounts are
      parsed locally from validated verbatim source text rather than trusting
      model-returned amounts; simple mass lists must retain every source entry.
      Original ingredient text/explicit mass is shown beside matches and kept
      through recipe handoff and saving, independent of amount/food edits.
      Each proposal can be replaced
      using the same grouped food search as manual logging, and its selected
      serving's calories and macros can be expanded for review. Administration → AI
      accepts multiple keys per provider (OpenAI, OpenRouter, Anthropic, Google Gemini) with an
      optional expiry, active credential and editable model. Task-specific
      provider/model assignments cover label parsing, food classification,
      describe and URL/photo recipe imports, with an optional shared fallback
      tried once on provider or proposal failures. Task models accept manual
      model IDs, can be saved without tokens and survive token removal/rotation;
      matching credentials are resolved when a request runs. Food classification
      is opt-in for any supported provider: manual search requests a
      recommendation explicitly; describe parses the text, searches each item
      in the catalogue, and asks the classifier to choose from that item's
      options without replacing stated amounts. Up to three decisions run
      concurrently while preserving item order. Review shows actual provider/
      model attempts, fallback and failure/skip reasons, distinguishing ordinary
      database ranking from classifier choices. Optional bounded, redacted
      request/response payload logs and correlated validation outcomes support
      debugging. Administration → AI toggles payload logging immediately, with daily
      UTC files, one-hour expiry and 10 MiB session/file limits. Logging starts
      off after every restart; disabling blocks in-flight response logs without
      deleting existing files. Blank/missing parser units explain proposal rejection and are
      never guessed; parsing failures retain attempts even without results.
      OpenRouter Jev uses typed choices through the Decisions API with a verified
      model ID (`typesafe/jev-1.13` or `~typesafe/jev-latest`), not chat completions.
      Generative classifiers share the same validated choice mapping and explicit
      abstention. Compact catalogue context omits full micronutrient profiles and
      previous quantities. Classifier failure leaves catalogue matches usable. Activity-only credential timestamps are batched
      in the background instead of encrypting the vault for every item. Key metadata
      includes creation and last-use timestamps. When
      `TRACKER_AI_VAULT_KEY` is configured, encrypted credentials and
      selection survive restarts in an age-encrypted file under
      `./.env/` (not SQLite). Without it, Proton Pass CLI can inject one
      provider token on each launch; website-added keys remain in memory. Neither backups nor
      API responses include secret values. Configure `TRACKER_AI_URL` only
      to override the provider endpoint (e.g. for a local test). No entries
      are saved before confirmation. Live logs confirmed empty-unit parser
      rejection and an invalid Jev alias/chat integration; the corrected prompts
      and typed Decisions path were confirmed working in a live retry.
- [x] Optional web-backed serving-size lookup for missing recipe volume measures:
      separate OpenRouter task, real Exa search, provider-verified source excerpt,
      automatic custom copy with unchanged per-100 g nutrition and the entered
      quantity/measure selected. Original evidence survives edits and backups;
      inline conversion adjustment preserves nutrition and diary history.
      Local mock/regression tests cover the flow; live-provider testing pending.
- [ ] Describe into a recipe.

### 6. Goals, check-ins, import
- [x] Portable personal JSON export/import into the signed-in owner, with
      category selection, automatic dependencies and keep/replace review;
      original-owner recovery remains separate (`docs/personal-data.md`).
- [x] Profile, goal setup, Monday check-in, targets history
      (API plus web setup/check-in; expenditure tuning still pending).
- [ ] MacroFactor import; compare expenditure estimates (CSV food log
      and XLSX weights/partial-day flags import; 5 223 food rows and
      412 weights verified locally; imported calories differ from the
      exported daily totals by ~0.77 kcal/day MAE over 363 days.
      Profile, percentage goal, 525 weekday-specific historic targets
      and daily reference expenditure now import. Continue model
      calibration and interval coverage testing).

### 6b. Recipe import
- [x] From URL (JSON-LD, then LLM fallback; live-site/provider testing pending).
- [x] From cookbook photo (live-provider testing pending).
- [x] Persist and display URL/cookbook-photo provenance and each ingredient's
      original source text and explicit mass after saving and replacing
      catalogue matches. Include provenance in backups; old recipes without
      it remain valid but cannot reconstruct discarded source information.
- [x] Add/change/remove a saved recipe's reference URL independently of its
      original import source, ingredients, nutrition and diary history.
- [x] Per-user Tandoor import with optional change watcher and reviewed
      updates (`docs/tandoor.md`, ADR 0012; live-instance testing and
      backup portability pending in `plan-tandoor.md`).

### 7. Native apps (`plan-tauri.md`)
- [ ] Tauri 2 shell for macOS and Android, native barcode scanner.
- [ ] Tauri 2 iOS shell.
- [ ] WidgetKit widget (today's calories/macros, trend weight).

### 8. Additional users and later work
- [x] Multiple password accounts and administrators, UUIDv7 provisioning,
      current-password authorization for recovery/promotion/demotion/disable,
      session-derived personal ownership and atomic last-enabled-admin protection.
      Disabled users retain records. Browser owner switches clear/reload private
      drafts/queues/photos; background jobs use their actual owner's context.
      Setup: `docs/authentication.md`; remaining stages: `plan-multi-user.md`.
- [ ] Temporary-password expiry, permanent account deletion/retention policies.
- [x] Direct food/recipe sharing from Diary and Library to enabled usernames,
      recursively copying personal dependencies with independent identity and
      no usage history. Repeated shares skip with warnings; cookbook photos
      require explicit inclusion. `docs/sharing.md`, ADR 0010.
- [ ] Passkeys; published catalogue later.
- [ ] Opt-in offline logging and sync in the app (ADR 0011).

## Food data spike (results)

Run: `cargo run --release -p tracker-import -- catalogue data
<database.sqlite>` to load CNF, FDC Foundation/SR Legacy/FNDDS/Branded,
then North American OFF products (CSV or gzip). Sources that were not
downloaded are reported and skipped, so any subset works. Options such as
`--cnf DIR` or `--off FILE` give a source's location outside the data
directory, which then becomes optional; a source that is
present but incomplete is an error naming it. This never deletes the
output database; repeated imports use each importer's existing skip rules.
Databases with any user rows are refused unless `--allow-existing` is
explicitly supplied, including inactive owners without activity. Categories
commit independently; a later failure does not roll back earlier imports.
Ignored catalogue spike tests write only to isolated temporary directories.
The following figures are historical spike results:

| Source | Foods | Time |
| --- | --- | --- |
| CNF 2026 | 5 993 | ~1 s |
| FDC Foundation | 395 | <1 s |
| FDC SR Legacy | 7 793 | ~1 s |
| FDC FNDDS | 5 432 | <1 s |
| FDC Branded | 482 410 (430 240 barcodes) | ~54 s |

What works:

- Household portions are there for generic foods: "Banana, raw" →
  "1 medium (18cm to 20cm long) = 118 g"; "Egg, whole, raw, fresh" →
  "1 large = 50 g". Branded foods get their label serving ("1 BAR =
  40 g", "1 CONTAINER = 150 g").
- CNF measure weights are grams (verified: banana medium = 118 g).

To fix before the search API:

1. **Branded foods drown generic ones** for plain queries ("banana"
   returns banana-flavoured products first; "sourdough" returns only
   brands). **Implemented:** search returns two groups like MacroFactor —
   *common* (CNF, Foundation, SR, FNDDS) and *branded* (FDC Branded,
   Open Food Facts) — with the user's recent/frequent and custom foods
   boosted above both. FDC catalogue provenance is now stored explicitly;
   reimport an older database to backfill it.
2. Short names win too easily; the canonical "Egg, chicken, whole,
   fresh or frozen, raw" loses to "Egg Benedict" for "egg". Usage
   history and the common/branded split should fix most of this.
3. Branded names are UPPER CASE: title-case for display.
4. Some label servings are junk ("39 = 39 g"): name numeric-only
   household text "1 serving".
5. CNF and USDA duplicate many generic foods; show the source, prefer
   CNF when both match equally.
6. `Œuf` does not match "oeuf" (FTS diacritic folding ignores
   ligatures): fold œ/æ in aliases at import.
7. Data quirks handled: CNF volume portions with impossible densities
   are dropped; FDC Foundation has portion rows without a food id.

## Barcode spike (results)

Five Canadian-shelf products scanned by the user:

| Barcode | Product | USDA | Open Food Facts |
| --- | --- | --- | --- |
| 0 640701 4 (UPC-E) | Kellogg's All-Bran Buds | – | ✓ stored as `06407014` |
| 0 64100 14452 1 | Kellogg's Corn Flakes | – | ✓ "1 cup (30 g)" |
| 0 59749 89878 2 | Selection Ketchup | – | ✓ no serving size |
| 8 720182 046987 | Maille Dijon mayonnaise | – | ✓ "15 ml" |
| 0 65684 11804 5 | Liberté Greek yogurt | – | ✓ "175 g" |

Conclusions:

- **USDA Branded is nearly useless for Canadian barcodes; Open Food
  Facts is the primary barcode source.** Keep USDA Branded for search
  (and US products), but consider dropping it if it only adds noise.
- 8-digit codes are ambiguous (UPC-E vs EAN-8) and databases differ:
  `core::barcode::lookup_candidates` tries both.
- OFF `nutriments` are **all in grams** (`sodium_100g: 0.633` = 633 mg;
  vitamins likewise) and energy may be only kJ: convert on import.
- OFF serving sizes are free text ("1 serving (1/3 cup) (30 g)") plus a
  numeric `serving_quantity`; some products have none. Millilitre
  servings are skipped when density is unknown, rather than treated
  as grams. Every food can still be logged using a virtual 100 g portion.
- Requests need a custom `User-Agent`; cache every hit as an `off` food.
  The API adapter is tested against a local HTTP mock; a live request
  has not yet been validated in this sandbox.

### OFF CSV export (local)

`data/off/en.openfoodfacts.org.products.csv` (13 GB; `.csv.gz` also
works) filtered to `en:canada` + `en:united-states`: **202 145 products
in ~32 s** (release). All five user barcodes now resolve locally with
no network call. The live API remains the fallback for products newer
than the snapshot. Re-download every few months; re-import skips
existing codes.

Findings for the search work:

- Many near-duplicates of varying quality (six unbranded "Corn
  Flakes" without servings; brand spelled `LIBERTÉ`/`Liberté`/
  `Liberte`). Rank branded results by completeness (has serving, has
  brand) and popularity: import OFF's `unique_scans_n`.
- Serving text is sometimes just a weight ("142 g", "150g"); treat like
  CNF bare weights and name it "1 serving (142 g)".
- OFF `alcohol_100g` is % vol, not grams, so it is not imported.

## MacroFactor export

`data/MacroFactor-*.csv` — food log, ~5 200 entries, 2024-08-14 to
2026-08-18. One row per entry:

- `Date`, `Time` (local, no time zone) → assume the current zone.
- `Food Name`, `Serving Size` (label: `g`, `serving`, `each`, `can`,
  `pieces`, …), `Serving Qty`, `Serving Weight (g)` = grams per one
  serving unit.
- ~55 nutrient columns, values are **totals for the entry**; blanks
  mean unknown, not zero.

Import plan: one `import` food per distinct name, one portion per
distinct serving label, nutrient profile per 100 g derived from the
totals ÷ (qty × serving weight). Watch for odd weights (e.g. an `ml`
row with 0.28 g/mL) and flag them rather than trust them.

`data/MacroFactor-*.xlsx` — full export. Sheets we use:

| Sheet | Rows | Use |
| --- | --- | --- |
| Scale Weight | 412 | Weigh-ins (`Weight (kg)`, `Fat Percent`) |
| Weight Trend | 776 | Historical reference; legacy comparison removed |
| Expenditure | 776 | Reference expenditure to validate ours |
| Calories & Macros | 363 | Daily totals (cross-check the food log) |
| Partial Logging | 29 | 7 "Yes" days are incomplete; "No" days are complete |
| Nutrition Program Settings | 525 | Past targets, weekday, mode (up to 7 different daily targets per program update; cannot be flattened into one weekly target) |
| Weight Goals | 1 | Goal, rate (% per week) |
| User Profile | 1 | Sex, birthday, height, activity |
| Recipes | 44 | Recipes (ingredients as text, steps) |
| Custom Foods | 100 | Custom foods with serving and nutrients |

Ignored: Micronutrients (in the food log), Body Metrics, exercise and
gym sheets. Note MacroFactor's goal rate is **% of body weight per
week**; support that as well as kg/week.

## Open questions

- Should custom foods ever be contributed back to Open Food Facts?

## Thoughts about features

- [x] It should be "mark as day incomplete"
    - Default to be to assume that a day is complete IF it is in the past and has entries
        - Today is assumed to be incomplete
        - Prior days without entries are "incomplete" so they are skipped from calculations
    - Prior days with entries but marked as "incomplete" do not contribute to calculations
- [x] Need a "library" section where I can see and edit custom items
    - [x] Custom foods
        - Editing a custom food should edit prior entries of that food (with a warning, unless you select "don't edit prior entries")
            - This updates all prior expenditure calculations
    - [x] Recipes
        - Editing a recipe should NOT edit prior entries of that food (with a warning, unless you select "edit prior entries")
            - This updates all prior expenditure calculations
            - The default is different to custom foods as it's more likely that a custom food was incorrectly input, but a recipe is updated moving forwards
- [x] Should be able to filter food sources when searching
    - [x] Should also be able to use up/down buttons to re-order the preferences so by default it shows USDA -> CNF etc, and this should persist between sessions
- [x] Should be able to favourite food items so they are prioritized in searches
- [x] There should be plot views for scale weight and estimatķed weight
    - Trend weight should show the scale weight in the background with less opacity
- [x] Estimated expenditure should include credible intervals (50% and 80%, model-conditional; calibration pending)
    - Should show a summary for each check-in (i.e., each Monday) of whether the estimate has increased, decreased, or stayed flat from the prior week to the one relevant to the estimate
- All plots should:
    - [x] Show the dates on the horizontal ticks
    - [x] Have horizontal (y-axis) grid lines in dash
    - [x] Be resizable to different dates - choose last 1W, 2W, 1M, 3M, 6M, 1Y, All time
        - [x] When plots are below 3M, show main line with scatter plots as well (e.g., the trend weight, but not the scale weight)
    - [x] Be scrollable
    - [x] Be hoverable so a cursor will highlight the values at the cursor position (move a vertical dashed line to highlight which date is being highlighted)
- [x] Each of the pages should have links to each of the main headers - it should be consistent.
    - [x] Main section links float in an always-visible bottom bar, with a
          filled, reversed-colour active section. Search/add-item flows and
          Settings leave all main sections unhighlighted. Content and the
          bar account for the phone's bottom safe area.
    - [x] The Settings page should be opened by a cog icon in the top left of the page.
- [x] Each of the settings sections should be in its own sub-page via tabsets (AI, export, restore, import, reset).
- [x] The "Describe food" page should be entered from within the "Add food" section
- [x] The "Add food" button should be replaced by a + symbol
    - [X] It should bring up options to "add food items to diary", "barcode scan", "add food items via describe", "create recipe" (first three work; recipe creation is disabled until implemented)
- [x] The "Weight" and "Expenditure" tabs should be shown as tabsets under a "Progress Reports" page
    - [x] This "Progress Reports" page should be a landing page dashboard
- [x] Should be able to edit previous weigh-ins
- [x] Adding a weight should be done through the + icon, not on the weigh-in progress page
- [x] The line width of the logged calories should be thinner when at the longer time scales (3M + ) and the line should generally be more transparent
- [x] The logged calories should be a purple colour
- [x] The line colour of the estimated expenditure should be orange, not green, to differentiate it from the weight trend
- [x] The estimated calories should be the last estimate when there is an absence of data - turn the line dotted in the figure to demonstrate this
- [x] In the figures, use banded vertical sections to show the months and change the x axis ticks to use "1st Aug" formatting
- [x] Add line plot showing estimated calorie deficit/surplus
    - Contains the 50% and 80% CrIs just like the expenditure plots (with dotted lines where there's insufficient data)
    - The line is blue in colour
- [x] The line plots have a date selector that defaults to "today" and sets the endpoint shown in the plot to the selected date
- [x] Entering Progress Reports from another section starts plots at 3M
      ending today. Switching reports within the section retains the selected
      range, dates, zoom and scrolling for that visit, without browser storage.
      Program dashboard plots default to All time within program boundaries;
      linked charts still share navigation while open.
- [x] Show a full-width horizontal reference line at y = 0 whenever it is
      within the visible axis range, including calorie balance and macro plots.
- [x] In the progress reports, the line plots shown in the boxes use the same colours as the underlying plots
- [x] The "create a custom food" should be possible to access via the + icon
    - [x] If a barcode is scanned and not recognized then it should switch to the page to create a custom food
- [x] It should be possible to use the camera app directly for the nutrition label, rather than importing a picture, like the barcode scanner
- [x] When a weight is edited, it should occur in-place, rather than in a section at the top of the page
- [x] Optional account setting shows empty diary hours within an inclusive
      start/end range (all 24 by default; midnight-wrapping ranges supported).
      Logged foods outside the range stay visible. Hour headers offer only
      food search, barcode scan and describe, defaulting food logging to the
      selected date and hour, including subsequent custom-food handoffs.
- [x] Place eat food entry in the diary on a timeline, grouping by 1hr blocks
    - [x] Allow the selection of multiple items in the diary, both by toggling an individual item, but also by clicking on a toggle by the grouped hour block to select all of its items quickly (as well as a toggle for the whole day) allowing for:
        - [x] Reassign to a different date and time
        - [x] Copy to date and time
        - [x] Create a recipe from items
    - [x] Should display the hour's calories and macros at the top of each hour's entries
    - [x] On mobile, delimit hours with a dark grey header containing the
          time in large serif type on the first row and reversed-colour
          summary macros on a dedicated second row; remove the side time
          strip while retaining the desktop timeline.
- [x] In the diary view at the top there should be information displayed about calories/macros remaining for the day
    - Consumed should be the 2nd view in the tabset
- [x] Should be able to import recipes and custom foods that have been exported by macrofactor
    - Workbook library sheets are previewed before batch confirmation. Invalid rows go to Library staging; recipe ingredient text/instructions are preserved. Background reconstruction uses Describe AI while exported nutrition stays authoritative.
    - [x] Repair workbook imports by user-scoped, unambiguous name matching on re-import; workbook recipes/custom foods belong to their actual source categories. Stable workbook identity preserves renamed canonical items; ambiguous matches go to staging.
    - [x] Reconstruct workbook recipe ingredients asynchronously with Describe AI and its configured fallback; persist resumable work without per-recipe confirmation. Keep exported nutrition authoritative until an explicit switch to calculated nutrition (ADR 0008).
    - [x] Staged recipes offer Import with AI opening the interactive recipe
      Describe flow and automatically processing existing ingredient text,
      without correction fields. Use total ingredient mass as the yield when
      rebuilding these recipes; preserve available exported nutrition and
      derive nutrition from catalogue ingredients only when it is absent.
    - [x] Library includes all user-imported foods, editing and history-preserving deletion, plus a staging area with visible attention totals per category, errors, correction and retry. Internal nutrient snapshots and reference catalogues are excluded.
    - [x] Staged custom foods offer Edit in the normal custom-food form with
      extracted serving/nutrients prefilled. Saving resolves staging without
      logging; original MacroFactor serving and nutrition remain visible as
      a read-only reference during correction and subsequent edits.
- [x] At the top of the diary, show a rolling seven-day preview with the
      active date always fourth and highlight it.
    - [x] Click a preview date to switch quickly; horizontal touch swipes,
          Left/Right keyboard arrows and preview arrows move one day back/
          forward without stopping at week, month or year boundaries.
    - [x] Be able to change the first day of the week in the settings (Sunday or Monday)
        - This will affect the check-in date for the program
    - [x] Should also be a date picker to switch to a different day not shown in the week (use a calendar icon)
        - In the calendar that appears, should colour the dates with a light blue when there are diary entries for that date so it's possible to quickly navigate back to the most recent entry
- [x] When editing a food in the diary, it should be possible to search for a different food (including using the barcode and label scanner) to replace it with
    - Edit should show buttons to quickly navigate to those options that would then directly replace that particular food item with the selected one
- [x] Repair canonical program storage and JSON export (priority over further
      import-only legacy exceptions): replace legacy placeholder starts with
      evidenced coverage dates and distinguish superseded zero-day goal
      versions from real program intervals. Preserve IDs, frozen priors and
      saved-target references; do not invent dates or silently merge histories.
      Prevent new invalid/overlapping intervals at the database/write boundary,
      including importer paths. Export must faithfully round-trip valid stored
      history, not merely hide invalid rows. Pending configurations without
      data use null dates; retained superseded versions have null dates and
      `superseded=1`. Shared evidence-based repair supports older JSON only
      in original-owner recovery. Personal import is canonical-only; legacy
      repair is isolated from normal queries and personal import.
      Rehearsed on isolated fixtures, not production data; upgrade precautions
      in `docs/program-history-repair.md`.
- [x] Preserve prior program estimates when starting a new program; provide a default maintenance interval and dated program dashboards with weight/expenditure changes and bounded plots.
- [x] Allow target-weight edits on explicit program dashboards, including
      archived/legacy programs, without changing dates, inference or check-ins.
- [x] New programs record a target weight in the preferred unit. Program and
      weight reports share dated starting/current scale and trend weights,
      changes and signed distance to target, plus average trend change from
      complete preferred-week-start weekly means. Expenditure reports show
      the latest estimate immediately below the chart and classify weekly
      mean change at strict ±3% thresholds only with two consecutive complete
      weeks of updated estimates within the same program.
- [x] Highlight program start/end spans with coloured bars at the bottom of progress plots.
- [x] Move user profile and first-day-of-week preferences to Settings → User, the first/default settings tab.
- [x] Move program history from Progress Reports to the renamed Goals & Programs page.
- [x] Delete mistaken explicit programs with confirmation, preserving diary/weights and repairing the timeline; retire their check-ins and keep later program starts unchanged.
- [x] Show live per-100 g and per-serving recipe nutrition at the top of
      manual, URL and photo drafts. Offer an optional named item yield
      (e.g. 12 tacos / 3 per serving), loggable by item, serving or grams.
- [x] Identify ingredients blocking recipe nutrition, distinguishing missing
      nutrients, unmatched foods and loading failures. Collapse ingredient
      editors by default into bordered, alternating-fill cards showing name,
      selected quantity/measure and macros for that amount. Missing any of
      calories/protein/carbs/fat blocks the calculated totals table; missing
      fibre/sugars contributes zero instead.
- [x] When creating a recipe
    - [x] It should be possible to use the describe ai feature to add multiple items to the recipe quickly
    - [x] Each time an ingredient is added its macros should be displayed in the list by 100g and chosen quantity, just like when adding it to the diary
    - [x] Scan a barcode to add an ingredient: the preferred match is added
          directly, several matches are offered in the search results, and an
          unknown code links to custom-food creation in a new tab so the draft
          is kept (scan again afterwards). Replacing an existing ingredient by
          scanning is not yet supported.
- [x] When adding foods to the diary and also to a recipe, the macros should be present when selecting which item is the one to add - use a toggle to see/hide them when in the main list
- [x] When searching for food items in the various search mechanisms (ai describe, manually, in a recipe etc) it should show when the last time that item was used (if at all)
- [x] Show a per-serving calorie/protein/carbs/fat overview beside each
      Library name using the diary's shared macro icons/chips. Use recipe
      yield or the labelled food serving, not last diary quantities; keep
      unknown values explicit and label a 100 g fallback when no serving exists.
- [x] Toggle read-only Library food/recipe details inline by clicking the
      item name: nutrition per 100 g/per serving, ingredients and original
      source amounts. Inline ingredients also show textual calories/protein/
      carbs/fat for their added mass beside the name, without shrinking the
      weight text. Keep Edit as a separate navigation action.
- [x] Put Library food/recipe Delete actions at the far right in a deep
      burgundy danger button, retaining confirmation and preserved history.
- [x] Make food sources easy to reorder on phones and desktop using the same up/down buttons; preserve saved preferences.
    - The default order should be "Custom", "recipes", "imported", "USDA", "CNF", "OFF"
- [x] Scale down the diary week fonts on mobile and allow all seven day columns to shrink without overlapping.
- [x] On narrow or short screens, smoothly fold the diary overview while
      scrolling, retaining bare macro progress bars and an expand/collapse
      caret. Cap the sticky panel at half the compact viewport.
- [x] Keep diary selection in place without folding/restoring the overview;
      only adjust a covered row enough to sit below the selected-item actions.
- [x] On mobile, start selection with a stationary hold on a food or hour
      header, then toggle foods/hours with taps instead of editing. Only
      Select whole day retains a checkbox; desktop keeps row/hour checkboxes.
      Swipes never select. A single food hold selects and arms dragging:
      continue moving without lifting to reassign it. Show selection actions
      only after a stationary release; any held movement keeps them hidden,
      including moving away and back. Remove visible grips and left spacers;
      retain selected-row mouse dragging and a keyboard-only Move action.
      Canceled drags leave the diary unchanged.
- [x] Disable text selection and long-press callouts across the touch UI,
      while retaining native text selection in inputs, textareas and editable
      text regions. Keep mouse/desktop text selection unchanged.
- [x] Manual food logging offers Log and Queue; date-specific tab-local
      queues support collapsed quantity/serving edits and logging all staged
      foods without repeating the add-food flow. Queues are also accessible
      from the diary and retain uncommitted items after a logging failure.
- [x] Tapping an open diary editor closes it without saving; remove redundant
      replacement links and keep Save amount compact.
- [x] Recipe diary entries link to the Library editor and support entry-only
      ingredient quantity/removal edits, saved as hidden immutable variants.
      Creating a recipe from selected foods can keep recipes as single
      ingredients or expand their underlying ingredients at logged quantities.
- [x] Selected diary foods offer immediate Copy or Queue copies at the
      chosen date/time. Queued copies join the target date's existing queue
      for quantity/serving review and further manual additions; source
      entries stay unchanged.
- [x] Show the latest diary quantity/measure beside last-used timestamps and
      restore both when selecting a food for manual diary addition.
- [x] Assign provider/model pairs by task independently of tokens and configure
      a shared fallback; optionally recommend catalogue food matches using a
      decision classifier on any supported provider. Describe supplies a
      separate list of database options for each parsed food item.
- [x] When searching for an item, the time of day should also factor into the match
    - It is most likely that the food item that was used around the same time is going to be used again (also use information about the number of times it's been imported)
- [x] When adding an ingredient, use the most recent quantity as the default entry, however, it should be time-specific. So adding milk to a breakfast uses the entry from the prior day in the morning, and adding milk to a evening snack should use the entry information from the prior evening (assuming it's added to both time points in both days)
- [x] Update all the edit/delete button actions so they use the icon and font layout used in the diary once an ingredient has been selected
- [x] Add a warning if today doesn't have a weight in
    - Small warning icon hover above the "Add" button (White exclamation mark in a dark-green filled circle)
- [x] Add a small blue warning over the "Goals and Progress" button at the start of the week (as defined in user settings) to remind you to check in with the goal prorgess
    - Clicking on it brings you directly into the check in
        - This has a separate page that shows you your new weekly expenditure estimate, whether it's gone up, down, or is flat relative to last week, the same stats for your trend weight, and what this means for your coming week's calorie goals.
- [x] When on mobile if you click on a food items quantity box then it should immediately enter into edit mode and select the whole text so it is possible to quickly remove and replace the text values
- [x] when items are searched to be added to the diary they should be ignored if they do not have the minimum necessary, macro details, EG calories, carbs, fat, and protein
- [x] Move routine explanatory text from diary, queue, food search and goals
      into sidebar-accessible tutorial pages. Keep validation, empty states,
      provenance and AI review warnings in context.
- [x] when adding food items to the diary using the various search items, whether that is directly searching for food items or using the replace functionality if it has been added via AI, describe the default viewing should show the macro information. It shouldn’t need to be manually to every time.
- [x] in the settings, the administrator setting should be grouped into their own page not included in the normal settings flow the AI and the user account should still have their own administrative pages though
- [x] Admin Accounts lists accounts, can disable or permanently delete
      sign-in access, and can export a selected user's personal JSON data.
      Password authorization and last-administrator protection apply;
      deleting access retains personal records (not a data-erasure action).
- [x] Admin AI includes a log browser and JSONL downloads by owner, UTC
      date and AI task. Opt-in payload logs are user-specific, including
      spawned classifier decisions and background reconstruction; unscoped
      setup calls use general files. Existing redaction and limits remain.
- [x] On touch devices, text controls keep a minimum 16px font to prevent
      focus-triggered mobile zoom while preserving user-controlled pinch zoom.
- [x] Add daily protein, carbohydrate and fat intake-versus-target plots
      to Progress, with a raw totals / deficit-surplus toggle. Historical
      targets follow the day's program/check-in; missing and incomplete
      intake stays unknown. Charts share date navigation and zoom.
- [x] Return specific, actionable check-in validation messages to both
      Goals & Programs and Weekly check-in instead of a bare HTTP 400.
      Distinguish missing/stale pre-week weigh-ins, missing program history,
      unavailable expenditure and unachievable targets; keep target rules.
- [x] Current-week check-in uses the phone's calculation date, the program
      active then and evidence through yesterday. Recent post-boundary
      weigh-ins support restarting after a logging break. First-day programs
      can use their confirmed prior; historical boundary calculations still
      exclude later evidence. Preserve separate same-week program targets.
- [x] The goals & progress page should have 2 tab groups/sub pages
    - The default view should be the current program's dashboard
        - The current program's dashboard should have an estimate of the date when you will reach the target based on a projection of the current weight trend's trajectory.
    - The second view should have a list of all programs that open up into their own dashboards
    - Within this main progress page there should be a + icon on right of the page that brings you to the page where you can create a new program
- [x] Implement keyboard shortcuts
    - In diary view:
        - A adds with search
        - D adds with ai describe
        - B scans a barcode
        - F creates a custom food
        - L scans a food label (custom food with the camera open)
        - R creates a recipe
        - T jumps to today
        - W adds weigh-in
    - General:
        - cmd + k = command palette
            - Allows navigation to all panes and conduct every action
            - The first match is highlighted; Up/Down move the highlight,
              Enter runs it and Esc closes the palette
        - G then D/P/O/L/S/T goes to Diary, Progress, Goals & Programs,
          Library, Settings or Tutorials (second key within 1.5 s)
        - ? lists the shortcuts available on the current page (also in
          the command palette and a desktop sidebar Shortcuts button)
        - Desktop (wide screen with a pointer) shows key hints beside
          Add menu items that have a shortcut on the current page;
          sidebar sections rely on the ? listing instead
    - Progress plots
        - O brings to the overview
        - W brings to weight
        - E brings to expenditure
        - C brings to calorie surplus
        - M brings to macros
        - T jumps to today
        - 1 selects 1-week
        - 2 selects 2-week
        - 3 selects 1-month
        - 4 selects 3-month
        - 5 selects 6-month
        - 6 selects 1-year
        - 7 selects all-time
- [x] Show empty hours should be mobile/desktop specific
- [x] The calorie balance plots should show the target deficit/surplus based on the program's goal
- [x] When a food has been used in the diary it should appear at the top of the whole search list - not just at the top of its source
    - Previously logged matches rank by favourites, usage near the chosen meal time, total usage frequency, then recency.
- [x] The add food to a particular time feature is working on desktop, but not on mobile
    - The options appear, but there isn't a way to click on any of them to trigger the addition
    - Raise the open hour menu's header above subsequent empty-hour headers so its links receive taps.
- [x] Add the w/e/c/m keyboard shortcut to the overview progress page
    - Chart-only keys (T, 1–7, arrows) stay listed only on report charts.
- [x] In the progress charts (and the program plots) show the change in the median estimate of the displayed metric over the time period being filtered
    - Weight trend, inferred expenditure and estimated balance report first-to-last
      in-window change; macro intake/target charts have no estimate to report.
- [x] It should be possible to change the time period displayed in the overview page, and this decision should be remembered between sessions
    - Use the same periods as the individiual plots
    - Buttons or keys 1-7 choose the period (default 3M); the choice is
      kept per device in local storage.
- [x] Allow the user to accept or reject the updated macro suggestions in the weekly check-in
    - Rejecting keeps the targets in effect the day before the week; one
      decision is kept per program-week (repeating replaces it).
    - [x] As part of the weekly checkin page it should show all past decisions (accept/reject) as well as what the suggestion was (relative to the at-the-time's macros i.e. increase/decrease calories etc by...)
- [x] The barcode/label scanner option should immediately activate the camera, not request to start it
    - Barcode scanners always open on arrival; the Label scan link opens the
      label camera (`scan=label`), while plain custom-food creation does not.
    - The + menus (including hour menus) and command palette offer "Scan food
      label", which opens that label camera directly.
- [x] New custom foods can be saved and logged (default), saved without
      logging (back to the diary day, or the Library), or saved and queued at
      their default serving for the chosen time, returning to food search to
      add more items before logging them together.
- [x] When on mobile, when you click on the + button, the hover menu should disappear if you click back on the main screen rather than going to one of the menu options
    - Any press outside an open Add menu closes it (all screen sizes).
- [x] There should be a way to mark the current day in the diary as "incomplete" if I know I'm not going to track the rest of the day and don't want to have to remember the next day when the option shows.
    - also get ride of the text in the diary summary box that says "Today’s log is provisional; it will count after today."
    - Mark day incomplete is offered for today and past days with entries;
      the marker persists so today stays excluded once it is in the past.
- [x] Redesign the UI to look modern and sleek, with a light/dark toggle
    - Rounded design system with semantic colour tokens (`web/src/app.css`):
      Inter with optical sizing, orange accent, pill tabs and chips, a
      branded desktop sidebar and a floating phone tab bar with a centred Add.
    - Diary calories show as an arch gauge beside the macro bars, with the
      figure in its opening, sized to stay clear of the arch; each hour is
      a card.
    - Sun/moon toggle in the Settings header and Settings → Appearance (Light, Dark,
      System), saved per device and applied before first paint.
    - Custom colour schemes: duplicate a built-in light or dark scheme, edit
      its base colours (surfaces, accent, status, macros, calorie tones,
      charts) and choose which scheme each mode uses. Saved to the account
      (`preferences.colour_schemes`, included in backups) and shared across
      devices, with a local copy for first paint; the Light/Dark/System
      choice stays per device. Tints and focus rings derive from base
      colours in CSS. Cmd/Ctrl+Z and Cmd/Ctrl+Shift+Z undo/redo edits.
- [ ] Swipe actions on phone diary rows (later).
