# Plan: Tandoor recipe import and change watcher

Decision: ADR 0012. Usage and setup: `docs/tandoor.md`. Builds on recipe
import (`plan.md` 6b), recipe history revision and Library staging
(ADR 0008).

## Requested outcome

- Each user can connect their own Tandoor instance by URL, including an
  external Caddy URL, and import Tandoor recipes without retyping them.
- Imported recipes go through the existing recipe-import review.
- An optional per-user watcher only warns which linked recipes changed in
  Tandoor since they were imported or last accepted.
- A manual pull fetches selected changed recipes into a review area. The
  current recipe stays in use until each update is approved. The pull
  chooses whether approval also updates previous diary entries (default
  off, as for recipe edits); review can change that choice.

## Design (as built)

### Connection (per user)

- Settings → Tandoor: base URL, Tandoor API token (read scope), connect
  (tests the token first), daily-check toggle, **Disconnect**. The token
  is write-only after saving; a blank token keeps the saved one.
- Tokens are sealed with AES-256-GCM in `tandoor_connections`, under a
  key derived from `TRACKER_AI_VAULT_KEY` with the user ID as
  authenticated data. They are never returned, exported or backed up.
  Without the vault key the feature is unavailable.
- `tandoor::client` is the only HTTP path to Tandoor: HTTPS only (any
  port, path prefixes kept), no credentials in the URL, no redirects,
  `application/json` responses up to 2 MB, 15 s timeout,
  `Authorization: Bearer <token>`. DNS answers are validated and pinned
  with `outbound`, shared with URL import.
- Address policy: hosts must resolve to public addresses unless an
  administrator lists them in Administration → Tandoor
  (`tandoor_private_hosts`) or the operator sets
  `TRACKER_TANDOOR_PRIVATE_HOSTS`. This
  protects the instance's network from its own non-admin users (blind
  internal probing, GET side effects, cloud metadata endpoints); it is not
  a control on administrators, who already run the host.

### Import

- `POST /api/v1/tandoor/import {recipe}` takes a recipe ID or a
  `/recipe/<id>` link on the connected origin. `GET /api/v1/tandoor/recipes`
  searches Tandoor and marks recipes already linked; a linked recipe is
  not imported twice.
- Mapping from `GET /api/recipe/{id}/` into `ModelRecipe`, then
  `match_recipe`, with no AI calls: name and servings; ingredients in step
  order, skipping headers and food-less lines; text = `original_text`, else
  "amount unit food (note)"; search = food name; measure = recorded amount
  and unit (`piece` when unitless; none for no-amount lines); grams only
  from g/kg; a USDA FDC ID ranks the local USDA food first.
- The review selects the matched food's portion for the measure, scaling
  only exact multiples (kg, L, lb), or shows a no-equivalent notice and
  prefills the serving-size lookup. Tandoor conversions are not used.
- Saving records the Tandoor recipe URL as import source and a
  `tandoor_links` row: recipe, Tandoor ID and accepted fingerprint.

### Bulk import

- Settings → Tandoor → **Import all from Tandoor** lists Tandoor recipes
  (100 per page, up to 50 pages) and queues those without a live link in
  `tandoor_imports`, keeping earlier skips and, after a complete listing,
  dropping unskipped entries Tandoor no longer has. Nothing is fetched in
  detail or saved.
- Library → Recipes lists the queue: **Review** opens Create recipe with
  `?tandoorImport=<id>`, which runs the single-recipe import against the
  current Tandoor version; linking removes the entry. **Skip** hides it
  until **Requeue skipped**. The queue belongs to the connection.

### Change detection

- Fingerprint = SHA-256 of name, servings and ordered ingredients (ID,
  food, unit, amount, note, no-amount flag, original text). Instructions,
  images, keywords and ratings never raise a warning.
- Opt-in daily watcher plus **Check now** in Library → Recipes. A
  background task wakes every 15 minutes and checks enabled users not
  checked for a day, sequentially, without AI.
- Link states: current, changed, removed (404; never deletes locally).
  A connection-level failure stops the check without changing states and
  is recorded on the connection until the next day.

### Pull and review

- Select changed recipes → **Pull selected updates**, with **Also update
  previous diary entries** (default off). Each version is stored in
  `tandoor_updates`; the Library recipe stays in use, unchanged.
- **Review update** opens the editor with the pulled version: lines with
  unchanged source text keep their reviewed food and mass; new or changed
  lines need review; lines removed in Tandoor are listed and dropped;
  ingredients added in the tracker are kept; the cooked yield is kept for
  confirmation.
- **Approve Tandoor update** saves through the existing recipe update and
  `revise_history` option, then accepts the version as the baseline.
  **Keep current** accepts it without changing the recipe; the warning
  returns only on the next Tandoor change.

## Stages

1. [x] ADR 0012 accepted; address and unit decisions resolved.
2. [x] Connection: settings UI, sealed token storage, Tandoor client with
       address policy, test connection.
3. [x] Single-recipe import via search or link into the existing review;
       link saved with baseline fingerprint.
4. [x] Watcher setting, background worker, Check now, Library warnings.
5. [x] Pull to review: pending updates, carry-over of unchanged lines,
       approve with optional history revision, keep current.
6. [x] Docs: `docs/tandoor.md`.

## Remaining work

- [ ] Live testing against a real Tandoor 2.x (and 1.5) instance through
      Caddy, including token scopes and the recipe search parameter.
- [ ] Portability: include links and pending updates in same-owner
      backups/restore (currently instance-only and lost on restore).
- [ ] Carry-over by Tandoor ingredient ID rather than identical text, and
      a side-by-side diff against the accepted version.
- [ ] Optional per-user check interval; per-recipe badges in the main
      Library list.
- [x] An Administration page for the private-host allowlist; the
      environment variable remains as a read-only additional source.

## Resolved decisions

- Address policy: public-only by default plus an administrator hostname
  allowlist, editable in Administration → Tandoor, merged with
  `TRACKER_TANDOOR_PRIVATE_HOSTS`.
- Units: import Tandoor's recorded amount and unit; the tracker's portion
  matching and serving-size lookup do conversions. Tandoor conversions are
  not used.
- Token storage: sealed in the database with a key derived from the vault
  key, rather than in the AI vault file, so per-user tokens need no
  expensive vault rewrite and stay bound to their owner.
