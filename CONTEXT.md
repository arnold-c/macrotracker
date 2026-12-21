# Macro Tracker — Domain Context

A self-hosted replacement for MacroFactor: log food and body weight,
estimate energy expenditure from the trends, and adjust calorie and
macro targets weekly.

## Glossary

### Users and sharing (password accounts and sharing implemented; passkeys planned)

- **User account** — one person's identity, with a username and password
  and planned optional passkeys as alternative sign-in methods for that same
  account. Password accounts, owner-scoped browser sessions, administrator
  provisioning/web recovery and OS-authorized host-local administrator recovery
  are implemented; setup is in `docs/authentication.md`. The original owner ID
  remains stable; new additional accounts use server-generated UUIDv7 IDs. JSON backups
  retain personal records and referenced catalogue foods, but not credentials
  or sessions; scheduled backup/disaster restore are in `docs/backups.md`.
  Each person has a separate account, diary, weigh-ins, profile, goals,
  programs, targets and personal Library. Sharing food never shares these
  personal records.
- **Administrator** — a user permitted to create accounts and temporary
  passwords, authorize account recovery and manage instance-wide AI keys
  and configuration. Multiple administrators are supported, with password-
  authorized promotion/demotion and atomic protection against demoting or
  disabling the last enabled administrator. Disabling preserves personal data;
  permanent deletion of sign-in access removes credentials and sessions but
  retains personal records. Administrators can password-authorize a user's
  personal JSON export before removing access; exports exclude credentials.
  Permanent personal-data deletion and temporary-password expiry remain planned. Administrative
  settings are unavailable to ordinary users; ordinary users can change their
  own password in their profile.
- **Shared copy** — an explicitly shared food or recipe copied into another
  user's personal Library immediately, without an acceptance step. Copying
  recursively includes mutable personal ingredients and nested recipes;
  reference catalogue foods retain shared IDs. Re-sharing skips an existing
  copy with a warning, including reusing previously delivered dependencies
  without overwriting recipient edits. Copies have fresh identity and no
  usage history or favourites; cookbook photos require explicit inclusion.
  The recipient can edit their copy without changing the sender's or anyone
  else's records. Usage and duplicate/deletion semantics: `docs/sharing.md`;
  decision: ADR 0010.
- **Shared catalogue** — a planned later food-search source (working label
  **Custom shared**) containing explicitly published custom foods and recipes.
  Saving defaults to the personal Library; publication requires a separate
  deliberate action. Shared catalogue items are available to all app users,
  not the public internet. Personal customization creates an independent copy,
  rather than editing the shared item in place. Publication/version-update
  permissions remain to be defined.

### Personal data portability

- **Personal data import** — importing selected personal records from a JSON
  export into the account currently signed in, including when the source and
  destination accounts have different internal IDs. The file does not grant
  access to or administrative permissions over its original account. Selection
  covers diary records, Library foods/recipes, weigh-ins and goals/programs;
  the imported records must retain their required food and program dependencies.
  This is distinct from same-owner JSON recovery or a whole-instance SQLite
  backup. Import merges by default, skips exact matches and flags differing
  duplicates or obsolete child values for explicit keep/replace review. It
  does not clear a category. Cross-account copies retain independent identity
  with repeat-import detection; new diary-only dependencies remain hidden from
  Library. “Goals & Programs” means program history and saved weekly targets,
  not calculated progress charts. Program intervals are preserved; incompatible
  overlapping histories are rejected, not silently resegmented. Usage:
  `docs/personal-data.md`.

### Food

- **Food** — anything that can be logged. Has a name, an optional brand,
  a source, a nutrient profile, one or more portions, and zero or more
  barcodes.
- **Food source** — where a food came from: `usda` (FoodData Central),
  `cnf` (Canadian Nutrient File), `off` (Open Food Facts), `custom`
  (created by the user, e.g. from a label scan), `recipe`, or `import`
  (reconstructed from a MacroFactor export).
- **Nutrient** — a single labelled component (energy, fat, sodium,
  vitamin D, …). The set covers every field on the US and Canadian
  Nutrition Facts labels, including optional ones, plus the extra
  fields MacroFactor exports (alcohol, caffeine, water, amino acids,
  omega-3 breakdown).
- **Nutrient profile** — a food's nutrient amounts per 100 g (or
  per 100 mL for liquids with a known density). This is the single
  canonical basis; everything else is derived.
- **Portion** — a named, human-friendly amount of a food with a gram
  weight: "1 medium", "1 slice", "1 scoop", "1 cup", "1 serving (label)".
  Grams, ounces and millilitres are portions too. Custom servings and
  equivalent measures with multiple countable items also derive a single-item
  portion: 19 chips = 50 g yields 1 chip = 50/19 g. The original label serving
  remains the nutrient-entry basis and default; logging 20 of the single-item
  portion scales every known nutrient by 20/19 without rounding its mass.
- **Serving-size lookup** — an explicit recipe action that researches a missing
  mass/volume equivalence and creates a custom copy with unchanged nutrition per
  100 g. A separate, opt-in `serving_lookup` AI task uses OpenRouter's real web
  search (Exa, up to three results), not the recipe URL parser or model memory.
  Supports metric tsp (5 mL), tbsp (15 mL), cup (250 mL) and mL; source volume
  conventions are reported and mass is scaled deterministically. Saving requires
  a source URL and verbatim quote present in provider-returned search evidence.
  This verifies the source excerpt, not the correctness of the model's reading;
  conversions remain estimates. No reliable result means no copy. Clicking
  **Find equivalent and create copy** authorizes lookup and creation, then selects
  the entered measure rather than retaining a mismatched fallback mass. The
  source reference is stored separately from editable portions, shown in recipe
  review and Library, and included in backups. **Adjust serving conversion**
  updates the copy in place while keeping per-100 g nutrition, original evidence
  and historical diary snapshots unchanged. Other household labels remain manual.
- **Default portion** — the portion pre-selected when logging a food.
  Chosen as: last portion used → label serving → most typical named
  portion → direct grams (100 g initially). Manual diary logging and newly
  added recipe ingredients restore both quantity and measure from the most
  recent diary entry within two hours of the chosen local meal time, falling
  back to the latest entry when no nearby use exists. Choose the meal time
  before selecting a food; changing it does not overwrite reviewed amounts. If
  that portion is no longer available, the normal default hierarchy is
  used instead. Legacy bare-mass portions convert to direct grams, keeping
  the total amount.
- **Barcode** — a GTIN (UPC-A, EAN-13, …) attached to a food. Stored in
  one normalised form so the same product always matches. A food may
  have several barcodes.
- **Label scan** — photographing a Nutrition Facts label to create a
  custom food. The result is always reviewed by the user before saving.
  The custom-food editor also accepts typed or keyboard-dictated Nutrition
  Facts text. Label AI fills only explicitly reported nutrient amounts,
  in registry units and per label serving; unmentioned fields and serving
  measures stay unchanged. Percent daily values are not nutrient amounts.
  The transcript remains visible for review and no diary entry is created.

### Recipes

- **Recipe** — a food made of ingredients. Its nutrient profile is
  normally derived from its ingredients and its yield. Workbook recipes
  retain authoritative exported nutrition until the user explicitly
  switches to ingredient-calculated nutrition during review.
- **One-time recipe edit** — an ingredient-quantity/removal change for one
  logged recipe, saved as an immutable hidden recipe variant (ADR 0009).
  The Library definition and other entries remain unchanged. Ingredient
  amounts start at the logged serving; saving uses calculated ingredient
  nutrition and retains the original raw-to-cooked ratio. Copies and nested
  recipes keep their saved variant. Create recipe from selected diary items
  can retain recipes/variants as single ingredients or recursively expand
  their underlying ingredients, keeping the logged cooked mass as draft yield.
- **Ingredient** — a food plus a quantity of one of its portions, inside
  a recipe.
- **Yield** — the total cooked weight and/or number of servings a recipe
  makes. Defines the recipe's "1 serving" portion. An optional countable
  item yield (e.g. 12 tacos, with 3 tacos per serving) also defines a
  "1 taco" portion; items, full servings and direct grams can all be logged.
  Recipe drafts, including URL/photo imports, preview nutrition per 100 g
  and per serving from current ingredient amounts and cooked yield. Missing
  calories, protein, carbs or fat block the totals table with a named
  ingredient warning. Missing fibre and sugars contribute zero to calculated
  recipe totals; other unreported nutrients remain unknown. Incomplete
  recipes can still be saved for repair. Workbook exports keep their
  authoritative nutrition until explicitly switched.
- **Recipe import** — creating a recipe from a web page URL or a photo
  of a cookbook page. These drafts are reviewed before saving. Batch
  MacroFactor workbook imports are the exception: the user confirms the
  batch once, and ingredient reconstruction is saved asynchronously for
  later review without individual confirmation (ADR 0008). URL and photo
  recipes retain their import source: a clickable URL or an embedded
  cookbook photo, stored with the recipe and included in backups. Each
  imported ingredient retains the original source text (including amounts
  and measure labels) and any explicitly supplied source mass, separately
  from its editable catalogue food and selected ingredient mass. Replacing foods or
  editing their amounts does not rewrite that source reference. Older
  recipes without saved provenance cannot recover it automatically. A saved
  recipe can also have a manually editable reference URL, independent of
  its import URL/photo; saving that link never changes ingredients, nutrition
  or historical logs.
- **Library** — user-owned recipes, custom foods and reconstructed
  imported foods, not editable reference catalogues. Workbook rows belong
  to `recipe` or `custom`; diary-only reconstructions remain `import` until
  explicitly converted. In Library → Imported foods, tap a name to view
  nutrition and servings. Checkboxes in every Library list select items for
  a floating, sticky action bar at the top: **Convert to custom foods** (imports
  only), **Delete selected**, or **Ignore in future searches**. Sharing remains
  available for custom foods and recipes. Actions require confirmation and
  apply atomically to the signed-in owner's selection; stale or inaccessible
  items abort the whole batch. Ignored foods move out of the main Library list
  into a collapsed-by-default **Ignored items** section above import attention,
  with only the section's outer box styled in blue, like the attention panel's
  layout. Expanding it shows normal-coloured food cards, usage information,
  selection and edit/delete controls. Name/brand
  filtering applies to both sections; counts distinguish active and ignored
  items. Ignored foods keep barcode matches and history. Each item's box also has the
  food-search **Circle X** icon with an **Ignore** label for one-click ignore,
  independent of checkbox selection. Ignored items replace that control with
  a circled backwards undo arrow and **Undo Ignore**. It restores only that
  item to the main list and future searches; the selection bar also offers
  **Undo Ignore** for selected ignored items, leaving other exclusions intact.
  These actions preserve food identity, nutrition and diary history.
  **Restore hidden suggestions** in food search still clears all the account's
  exclusions at once.
  Conversion changes the existing food's source to `custom`, moving it out of
  Imported foods and import-filtered search without making a duplicate. It
  preserves identity, import metadata, nutrition, portions, barcodes, favourites,
  recipe references and historical diary snapshots. Subsequent corrections use
  the normal custom-food editor; conversion itself does not recalculate history.
  **Edit** on an imported food uses that same editor. Successfully saving changes
  also promotes it to `custom` atomically, with the same identity and import
  metadata. Opening or cancelling the editor, failed validation and failed saves
  leave it imported. The editor's existing history-update choice still controls
  whether edited nutrition is applied to past entries.
  Internal exported nutrient snapshots are hidden from Library and search.
  Edit/Delete/Remove controls across the app share the diary's pencil/trash
  icon-over-small-label layout, including queue, recipe, import, weight,
  program and credential actions. Accessible names identify the target;
  confirmations and disabled states remain unchanged. Library Delete stays
  deep burgundy at the far right.
  Deletion removes a food from Library and future searches, preserving
  diary entries, their portions and nutrient snapshots. Clicking a Library
  item name toggles a read-only inline view of its nutrition and, for
  recipes, ingredients and source references. Edit remains a separate
  action opening the editor. Library names also show calorie/protein/carbs/
  fat chips for one recipe serving (cooked yield divided by servings) or
  the primary labelled food portion. This overview ignores last-used diary
  quantities. Foods without a stored serving use an explicitly labelled
  100 g overview; missing main macros remain unknown. Every item shows its
  diary-use count and last-used date (or **Never logged**). Counts include live
  imported diary entries, but exclude deleted entries, recipe membership and
  other users' logs. The latest eaten timestamp supplies its recorded local
  date, not the browser's current time zone or insertion order.
- **Database foods** — Library → Database foods lists shared reference
  catalogue foods (CNF, USDA, Open Food Facts) the signed-in owner has live
  diary entries for; recipes, custom and imported foods are excluded. Items
  show their catalogue, serving chips, usage and the read-only inline view.
  They cannot be edited, deleted, selected or shared from this page; the only
  action is per-item **Ignore** / **Undo Ignore**, with the same collapsed
  Ignored items section and name/brand filtering as other Library lists.
- **Import staging** — durable workbook rows needing correction or
  review, with attention totals by category visible on the Library page.
  Missing mass, ambiguous names, AI failures and automatically reconstructed
  recipes remain accessible here. Queued/processing counts are separate.
  Original rows, ingredient text and instructions are retained. Custom-food
  corrections open the normal custom-food editor with extracted serving and
  nutrient amounts prefilled; unknown mass and nutrients are not guessed.
  Saving resolves the staged row atomically without logging a diary entry.
  MacroFactor custom foods show the original exported serving and nutrient
  totals as a read-only reference, preserved separately from later edits.
- **Workbook repair** — re-importing a workbook promotes a uniquely named,
  user-owned legacy imported food in place, retaining its food ID and
  historical snapshots. Ambiguous matches and collisions with independently
  created library items require attention instead of an automatic merge.
  Completed library edits and deletion tombstones are not overwritten.
- **Tandoor link** — a saved recipe imported from the user's own Tandoor
  connection, with the accepted Tandoor version's fingerprint. An optional
  daily watcher and **Check now** only warn when linked recipes change or
  are removed in Tandoor. Instruction-only changes are ignored. Links are
  not yet included in exports or backups.
- **Tandoor update** — a manually pulled new Tandoor version
  awaiting review in Library. The current recipe stays in use until the
  update is approved through the recipe editor, with the pull's chosen
  history option (default: preserve prior entries). Dismissing acknowledges
  that version without changing the recipe. Usage: `docs/tandoor.md`;
  decision: ADR 0012.

### Logging

- **Log entry** — a food eaten at a timestamp: food + portion + quantity.
  It keeps a snapshot of the nutrients at logging time, so editing the
  food later does not rewrite history unless the user explicitly opts to
  recalculate prior entries when editing a library item. Custom-food edits
  default to recalculating; recipe edits default to preserving snapshots.
- **Diary queue** — uncommitted food drafts for a chosen local date, kept
  in the current browser tab across navigation and refreshes. Manual logging
  offers **Log** (immediate diary entry) and **Queue** (stay in the add-food
  flow). Queued quantities and serving measures can be changed behind an
  edit toggle. **Log queued foods** commits only the chosen date's drafts;
  successful entries leave the queue, while failed/pending drafts remain
  for retry. Queuing alone does not affect diary totals or last-used history.
  **Queue copies** prepares selected diary foods at a destination date/time
  in this same queue, retaining their quantities and editable serving choices
  and allowing more manual additions. Source entries are untouched. Queued
  copies are new logs using current food nutrition; immediate **Copy** retains
  the original nutrient snapshots. Retired/bare measures fall back to direct
  amounts preserving the source mass. This is separate from Library import
  staging and is not offline sync.
- **Diary hours** — entries are grouped by their recorded local hour. By
  default only populated hours appear. Settings → User can enable empty
  hours within a saved inclusive start/end clock-hour range (default 00–23).
  A range such as 07–00 wraps through midnight and includes both endpoints;
  headers stay in chronological order within the selected date, so 00:00 is
  the start of that date, not tomorrow. Populated hours outside the range
  remain visible. These display preferences belong to the account.
  Each hour header's Add menu offers only food search, barcode scan and
  describe. Those flows and subsequent custom-food handoffs default to the
  selected diary date and that hour's `HH:00`, with the final logging
  date/time still editable. The main Add menu retains all its options.
  Empty hours are display/drop targets, not logged intake or selectable foods.
- **Diary controls** — on narrow (under 900 px) or short (at most 900 px
  high) viewports, scrolling folds the sticky macro overview smoothly into
  bare progress bars. Folding preserves the expanded page's scroll range,
  leaving freed space below the entries so short diaries cannot bounce between
  folded and expanded states. Automatic unfolding waits until the overview's
  marker returns to the viewport. Up/down carets collapse/expand the overview
  and the selected-food actions independently; a manual overview choice stays
  in effect while scrolling until another diary date is selected.
  Selection leaves the overview state
  and row position unchanged unless the actions cover the row, in which case
  it is placed just below them. The actions include **Unselect all**; folding
  actions retains the selection and visible selected count. The shared
  **Remove** action is burgundy; rows have no separate Edit/Remove controls.
  Tapping a row (or activating its food-name button by keyboard) opens its
  inline quantity/serving editor, one entry at a time; a second tap closes it
  without saving. Save amount is compact, with no replacement links. Recipe
  entries link to the Library editor and offer a separate one-time edit.
  On mobile, only **Select whole day** retains a checkbox. Stationary
  touch holds on a food or hour header start selection and close the editor;
  subsequent taps toggle foods or entire hours instead of opening editors.
  A food hold also arms dragging: keep the same finger down and move it to
  another hour to reassign the selection. Selected-food actions stay hidden
  during the hold and appear only on a stationary release. Any movement during
  the held gesture keeps them hidden, even after returning to the original
  position, and is tracked across selection rendering and row replacement.
  No second hold is needed. Rows have no visible drag grips or left spacers;
  selected rows support mouse dragging and a keyboard-only Move action that
  becomes visible on focus. Native scrolling/swiping before the hold threshold
  does not select or drag; canceled drags do not reassign foods.
  Clearing selection returns to editing. Desktop retains food/hour
  checkboxes, and keyboard activation also selects while selection is active.
  Horizontal touch swipes navigate one local day: right goes back, left
  goes forward, without selecting foods or opening editors. On the mobile
  layout, a right-to-left touch swipe starting on a food instead slides it
  over a burgundy **Delete** button, in two levels: a deep swipe (60% of the
  row, at least 160 px) deletes on release; a short one (at least 40 px)
  leaves the button open, and tapping it is the confirmation. Tapping the row
  or elsewhere, or swiping it back, closes it. Swiping a selected food slides
  and deletes the whole selection together (**Delete N** on each row); any
  of its revealed buttons confirms, and a tap or swipe on any of its rows
  closes or continues them all. An unselected food moves and is deleted alone.
  Desktop, mouse and pen input keep checkboxes and **Remove** (which still
  asks for confirmation). After any diary deletion, an undo arrow floats in
  the bottom-right corner for 10 s; it restores the latest deletion's
  entries (clearing their tombstones atomically, with their original
  snapshots). A later deletion replaces the undo offer. Vertical scrolls,
  stationary holds, form controls and the keyboard Move action do not navigate. Left/Right
  keyboard arrows and the preview's arrow buttons also move one day; typing
  in an input retains its normal keyboard behavior. The rolling seven-day
  preview always centers the active date in its fourth position, across week,
  month and year boundaries. The preferred week start still governs the
  expanded monthly calendar and check-ins, not this rolling preview.
  On touch devices, app text cannot be selected and long-press callouts
  are disabled, including in the sticky overview and selection actions.
  Inputs, textareas and editable text regions retain native selection and
  callouts for editing/copying entered text. Mouse/desktop text selection
  is unchanged. Reduced-motion preferences disable folding animation.
- **Day** — a calendar day as seen by the phone. Each log entry and
  weigh-in records the phone's time zone when it was made and belongs
  to the phone's local date at that moment (midnight boundary).
  Travelling does not move past entries to other days.
- **Logged day** — a day the user marked as fully logged (or that has
  entries and is not flagged incomplete). Only logged days count as
  intake data; an empty day is *missing*, never zero.
- **Time-aware search** — favourites stay first, followed by the number of
  diary uses within two hours of the intended meal's local clock time, then
  total frequency and recency. Imported diary entries count as uses; deleted
  entries, recipe membership and other users' history do not. Each historical
  time uses its recorded IANA zone (including DST), wrapping at midnight.
  Manual logging supplies the meal time; other searches use the browser's
  current local clock. Without time context, existing frequency ranking stays.
- **Hidden search suggestion** — a per-account food exclusion saved on the
  server. The circled X beneath a search result's star hides it from name
  searches (including AI catalogue matching); Restore hidden suggestions clears
  that account's exclusions. This does not delete foods, favourites or diary
  history, and barcode matches remain available. Exclusions are included in
  backups and the Library category of personal exports/imports.
- **Last used** — the latest non-deleted diary entry for a food and the
  current user, ordered by eaten timestamp rather than insertion time.
  Displayed in that entry's recorded local date and time zone. Recipe
  membership alone does not count as having eaten a food. Search shows the
  last quantity and measure in parentheses beside the recorded time.
- **AI describe** — describing food in words ("two eggs, a slice of
  sourdough with butter, a medium banana") by text or voice. The AI
  proposes matched foods, portions and quantities; the user confirms
  before anything is logged. Works for the diary and for recipes. Each match
  shows its verbatim source ingredient text. Explicit leading mass amounts are
  read locally and take precedence over model-returned quantities; simple mass
  lists must retain every source entry. Recipe ingredients preserve the source
  text and explicit source mass independently of edited quantities and foods.
  Household measures and complex prose still require model parsing and review.
- **Food classifier** — an optional decision model using any supported AI
  provider. For each parsed describe item, the database supplies a list of
  catalogue options and the classifier chooses the best existing option.
  It also recommends matches for manual searches. It may abstain; all
  proposals remain reviewable. Classification changes candidate ranking,
  not the parsed amounts or diary entries. OpenRouter Jev uses the separate
  typed Decisions API, not chat completions; `~typesafe/jev-latest` requires
  its leading `~`. Short option labels map to the supplied catalogue IDs,
  with an explicit abstention option. Context includes identity, portions,
  basic nutrition and the user's last-use timestamp, not full nutrient
  profiles or previous quantities.
- **AI task model** — a provider and freely entered model ID assigned to a
  feature (label parsing, classification, describe, recipe import or serving-size lookup),
  independent of tokens. Model choices can be saved before credentials
  exist and survive token expiry, removal and rotation. At request time,
  the server uses a matching, unexpired active credential, otherwise the
  newest unexpired credential for that provider. Unassigned features use
  the active AI configuration; classification stays disabled until assigned.
- **Fallback AI model** — an optional shared provider/model pair retried
  once when a task's primary model is unavailable or produces an invalid
  proposal. Its credential is also resolved at request time. This is
  separate from non-AI catalogue search ranking.
- **AI attempt report** — redacted evidence of which provider/model was
  actually requested, whether it responded successfully, reported model and
  request ID, API mode, timing, fallback use and static validation errors.
  HTTP 200 alone does not mean a proposal is valid: blank food units are
  rejected, not guessed. Parsing reports remain available when no proposals
  are returned. Distinct from a saved model choice or credential last-used
  timestamp. A describe item explicitly says
  when it is using ordinary database ranking instead of a classifier choice.
- **Temporary AI payload log** — an opt-in, time- and size-limited server log
  of request/response bodies and correlated validation outcomes for diagnosis.
  Controlled by an administrator-only Administration → AI toggle, off after
  every restart.
  Daily files use UTC dates and separate hashed owner filenames, attributed
  from verified sessions or background job ownership (including spawned
  classifier calls). Unscoped setup calls use general files. Admin AI offers
  owner/date/task browsing and JSONL downloads with bounded reads; ordinary
  users cannot read these logs. Enabling lasts at most one hour with a 10 MiB
  session/file limit. Contains sensitive food text; authentication values
  and image data are redacted. Turning it off retains existing files, but
  stops logging even for in-flight calls. Excluded from backups.

### Application diagnostics (planned)

- **Per-user application log** — administrator-enabled application-wide
  diagnostics, with each authenticated user's events in separate server-side
  files so the operator can investigate bugs retrospectively. This is distinct
  from temporary AI payload logging and is not implemented yet. Attribution
  must use the verified account ID, not usernames supplied by requests.
  Recommended contents are correlated request outcomes, safe validation reasons
  and background-job events, not passwords, cookies, tokens, keys or uploaded
  health-data payloads. Anonymous/startup events need a separate instance log.
  Retention, rotation, automatic shutoff and browser-error coverage remain to
  be agreed; diagnostics are excluded from personal JSON exports/backups.

### Body and energy

- **Weigh-in** — a body weight measurement at a timestamp.
- **Trend weight** — the filter's latent tissue-weight estimate during
  each program, excluding short-term water fluctuations. It is the
  same state used by expenditure and check-ins. When inference cannot
  be seeded, a causal measured-day EWMA is shown as a fallback.
- **Intake** — energy eaten on a logged day.
- **Expenditure** — latent daily energy burned, estimated jointly with
  tissue and water weight from complete intake and raw weigh-ins. A
  linear-Gaussian filter gives 50% and 80% model-conditional intervals.
- **Energy density** — kcal per kg of body-weight change used to convert
  weight change to energy (about 7700 kcal/kg).
- **Profile** — sex, birth date, height and activity level. Editable at
  any time.
- **Formula estimate** — expenditure from the Mifflin–St Jeor equation
  and the profile. Suggests the mean of a new program's prior.
- **Expenditure prior** — a user-confirmed normal distribution (mean and
  standard deviation) frozen when a program starts. The default standard
  deviation is 20% of the formula estimate. Later profile edits do not
  change the confirmed prior.
- **Program** — a dated interval with a goal and a frozen expenditure
  prior. Starting a new one ends its predecessor on the previous day
  and resets inference only from the new start date. Older programs,
  estimates and check-ins remain visible. Main reports combine program
  intervals; each program dashboard shows only its own interval.
  Start dates advance chronologically; a new program cannot replace
  an existing program's start date. Deleting a mistaken explicit program
  retires its check-ins but keeps all diary and weight data. Its
  predecessor (or default program) absorbs its interval and inference
  is recalculated there; later program starts and priors are unchanged.
  The implicit default program cannot be deleted.
  MacroFactor's exported expenditure
  is reference data, never evidence.
- **Canonical program history** — stored dates, exports and dashboards agree.
  Legacy placeholder starts are anchored to the owner's earliest recorded
  diary/completeness/weigh-in date. Priors, IDs and saved targets stay intact.
  Evidence of same-day supersession retires the empty version, not its targets;
  unknown malformed or overlapping histories fail atomically rather than
  inventing dates. Database constraints enforce valid non-overlapping intervals.
  Personal import accepts canonical metadata only, without legacy date repair;
  upgrade/recovery compatibility remains isolated to those operations.
- **Superseded goal version** — retained configuration with `superseded=1`
  and null start/end dates. It is not a program interval, but keeps its ID,
  numeric values and saved-target references in both export formats.
- **Pending goal configuration** — no recorded coverage yet, represented by
  a null start/end and `superseded=0`, never a fake calendar date. Its first
  recorded day supplies its start; without data there is no dashboard or
  expenditure estimate. See [program history repair](docs/program-history-repair.md).
- **Default program** — maintenance from the first diary or weigh-in
  date until the day before the first explicit program, or through today
  if none exists. Its formula prior is frozen once a profile and weigh-in
  allow inference. It supplies inferred maintenance targets without
  requiring an explicit goal or check-in. Missing estimates stay unknown.
- **Sufficient evidence** — 10 days with both complete intake and a
  measured weigh-in within the preceding 14 days. Without sufficient
  evidence the expenditure mean carries forward and uncertainty grows.
- **Weight goal progress** — first and latest available scale and trend
  weights within the program, with their dates, changes since the first
  value and signed remaining change (target minus latest). Average weekly
  trend change compares the first and last complete preferred-week-start
  weekly mean trend weights, divided by elapsed weeks. Partial boundary
  weeks and weeks missing daily trend estimates are excluded; at least
  two complete weeks are required. Main weight reports show the current
  program's progress; historical progress stays in program dashboards.
  Goals & Programs defaults to the current program dashboard, with a separate
  All programs view and a + link to program creation. The ongoing dashboard
  projects a target date from a linear fit to the latest 14 days of trend
  weight (at least eight estimates spanning seven days, latest no more than
  seven days old). It extrapolates from the latest trend weight, not the
  configured goal rate. Missing targets, insufficient/stale evidence, flat
  or wrong-direction trends have no projected date; crossing the target
  from the program's initial trend weight is reported as reached. This is
  a changing estimate, not a promise or an input to check-in calculations.
- **Weekly expenditure direction** — compare the weekly mean estimates
  for the latest two consecutive completed weeks, aligned to the preferred
  week start and contained in one program. Both weeks must have an updated
  estimate on all seven days; priors, carried estimates, missing days or
  fewer than two completed weeks mean insufficient data. A change above
  +3% is increasing, below −3% is decreasing, otherwise flat. The latest
  expenditure estimate is shown separately, even if prior-only or carried.

- **Macronutrient progress** — daily protein, carbohydrate and fat intake
  compared with the target applicable to that historical day (program,
  confirmed check-in or imported weekday target). Raw charts show intake
  and target; balance charts show intake minus target, positive for surplus
  and negative for deficit. Explicit zero amounts are valid. Unlogged days,
  explicitly incomplete days and nutrients missing from any entry stay
  unknown rather than becoming zero; today's intake is provisional.
  The three charts share date navigation and zoom.

### Goals

- **Goal** — the user's objective: lose, maintain or gain, with a goal
  rate (kg or lb per week), an absolute target weight and a macro strategy.
  Target weight is stored in kg and displayed in the preferred weight unit;
  legacy/imported goals and the default program may have no target. It is
  a progress reference, not a change to weekly calorie calculations.
  Explicit programs, including archived ones, can have their target weight
  set or corrected from their dashboard. This updates only the progress
  reference, not dates, goal rate, frozen prior, inference or check-ins;
  the implicit default program has no editable weight target.
- **Check-in** — a reminder at the preferred week boundary (Monday by
  default, optionally Sunday) to confirm that week's targets. Current-week
  confirmation uses the program active on the phone's local calculation
  date and evidence through yesterday, including weigh-ins recorded after
  the week boundary. A program starting today can use its confirmed prior
  and a recent earlier weigh-in; gaps in calorie logging remain unknown,
  not zero. Explicit historical boundary calculations never use later
  evidence. Targets are saved independently per program and calendar week,
  so a mid-week restart does not overwrite the preceding program's targets.
- **Check-in decision** — a check-in first previews its suggested targets
  beside the targets in effect the day before the week. Accepting saves the
  suggestion; rejecting keeps those earlier targets for the week (and needs
  some to exist). The decision, suggestion and earlier targets are kept as
  check-in history; repeating a week's check-in replaces its decision.
  Confirmations from before decisions were recorded have no history entry.
- **Targets** — daily calorie and macro amounts. Saved check-in targets
  apply to their own program and week and are kept as history. Without
  a saved check-in for the applicable program, targets are derived from
  that program's expenditure estimate, goal rate and macro strategy.
  Default-program targets use maintenance; they are not zero when the
  estimate is missing.

### Preferences

- **Unit system** — kg (default) or lb for body weight; the canonical
  stored unit is always kg.
