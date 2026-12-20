# Plan: Tandoor recipe import and change watcher

Decision: ADR 0012 (proposed). Builds on recipe import (`plan.md` 6b),
recipe history revision and Library staging (ADR 0008).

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

## Design

### Connection (per user)

- Settings → Integrations → Tandoor: base URL, Tandoor API token (read
  scope), **Test connection**, **Disconnect**. Token is write-only after
  saving, like AI keys.
- Tokens are stored encrypted in the server vault keyed by user ID, never
  in JSON exports, personal backups or browser responses. The connection
  requires a configured vault; without one, it is unavailable rather
  than kept in memory and silently lost on restart.
- A dedicated Tandoor client, separate from `recipe_import::fetch_page`:
  HTTPS only, valid certificate, no credentials in the URL, no redirects,
  `application/json` responses up to 2 MB, 15 s timeout,
  `Authorization: Bearer <token>`. DNS answers are validated and pinned
  as in `fetch_page`.
- Address policy: by default the configured host must resolve to public
  addresses, so a Caddy URL works when its DNS name is public. Administration
  holds an allowlist of hostnames permitted to resolve privately (split DNS,
  LAN-only Tandoor). This protects the instance's network from its own
  non-admin users (blind internal probing, GET side effects, cloud metadata
  endpoints); it is not a control on administrators, who already run the
  host.

### Import

- `POST /api/v1/recipes/import-tandoor {url | recipe_id}`; the URL form
  extracts the recipe ID and must match the configured host.
- A Tandoor picker searches `GET /api/recipe/?query=…` and marks recipes
  already linked; importing a linked recipe offers **Pull update**
  instead of creating a duplicate.
- Mapping from `GET /api/recipe/{id}/` into the existing `ModelRecipe`,
  then `match_recipe`, with no AI calls:
  - `name` → name; `servings` → servings.
  - `steps[].ingredients[]` in order, skipping `is_header`.
  - text = `original_text`, else "amount unit food note".
  - search = `food.name`.
  - amount and unit are imported as recorded (`amount`, `unit.name`).
    Tandoor's own unit conversions are ignored.
  - grams = explicit mass only (g/kg), kept as the source reference.
  - `no_amount` ingredients (e.g. "salt to taste") import with quantity 0
    and a review flag.
  - If `food.fdc_id` matches a local `usda` food `source_id`, rank it first.
- Proposal ingredients gain optional `amount`/`unit`. The review applies
  them to the matched food with the existing `describedSelection`
  (mass units, metric volumes and named portions such as "slice"). When the
  food has no equivalent, the existing "no equivalent for <unit>" warning
  and **Find equivalent and create copy** serving-size lookup are offered;
  no mass is guessed.
- Saving records the Tandoor recipe URL as the import source, plus a
  **Tandoor link**: owner, recipe food ID, Tandoor recipe ID, accepted
  fingerprint, accepted mapped payload, per-ingredient Tandoor ingredient
  IDs, `updated` timestamp and last-check state.

### Change detection

- Fingerprint = hash of the normalized nutrition-relevant subset: name,
  servings and ordered ingredients (ID, food, unit, amount, note,
  header/no-amount flags, original text). Instructions, images, keywords
  and ratings are ignored, so they never raise a warning.
- Per-user **Watch Tandoor for changes** setting, off by default, with a
  check interval (default daily) and a **Check now** action. One background
  worker checks linked recipes sequentially; no AI, no paid calls.
- Outcomes per link: unchanged, **Changed in Tandoor**, **Removed from
  Tandoor** (404; never deletes locally), or a connection-level warning
  (401/403/unreachable) shown once, without retry loops.
- Library shows a count of changed recipes and a badge on each one.
  **Check now** is also available when the watcher is off.

### Pull and review

- Select changed recipes → **Pull updates**, with **Also update previous
  diary entries** (default off). Each pulled version becomes a pending
  **Tandoor update** in a Library review section beside import staging.
- The pending draft is built from the new Tandoor version, carrying over
  the current local food matches and amounts by Tandoor ingredient ID
  (falling back to identical source text). The current cooked yield is
  carried over and must be confirmed. Review shows ingredient
  additions, removals and changes against the accepted baseline; locally
  added ingredients absent from Tandoor are flagged keep/remove.
- **Approve** opens the normal recipe editor and saves with the existing
  `RecipeUpdate { revise_history }` path, then advances the link's
  accepted fingerprint. **Dismiss** acknowledges that Tandoor version
  without changing the recipe; the warning returns on the next change.
- Until approval, logging, search and sharing use the current recipe.
  Editing or deleting the local recipe while an update is pending keeps
  the pending update, which is re-based on approval.

### Portability

- Links, baselines and pending updates are included in same-owner
  backups/restore. Cross-account personal import and shared copies do not
  carry links (connections are per user).

## Stages

1. [x] ADR 0012 accepted; address and unit decisions resolved.
2. [ ] Connection: settings UI, vault storage, Tandoor client with
       address policy, test connection. Tests: URL/redirect/address/size
       rejection, token never returned or exported.
3. [ ] Single-recipe import via picker or URL into existing review; link
       saved with baseline. Tests: mapping fixture from a real Tandoor
       response (headers, no-amount, g/kg, volume and named units, fdc_id);
       recorded units select matching portions or show the no-equivalent
       warning.
4. [ ] Watcher setting, background worker, Check now, Library warnings.
       Tests: fingerprint ignores instructions; changed/removed/auth states.
5. [ ] Pull to review: pending updates, carry-over matching, diff view,
       approve with optional history revision, dismiss. Tests: current
       recipe unchanged until approval; history revised only when chosen.
6. [ ] Docs: `docs/tandoor.md` (setup, Caddy notes, token scope); backups
       and reset include the new tables.

## Resolved decisions

- Address policy: public-only by default plus an administrator hostname
  allowlist.
- Units: import Tandoor's recorded amount and unit; the tracker's portion
  matching and serving-size lookup do conversions. Tandoor conversions are
  not used.
