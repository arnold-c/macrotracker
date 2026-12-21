# Tandoor recipe import

Import recipes from your own [Tandoor](https://github.com/TandoorRecipes/recipes)
instance instead of retyping them, and get warned when they change there.
Decision: ADR 0012. Plan and remaining work: `plan-tandoor.md`.

## Server setup (administrator)

- `TRACKER_AI_VAULT_KEY` must be set (64 hex characters, the same key that
  encrypts AI credentials). Tandoor tokens are sealed with a key derived from
  it and bound to each user. Without it, Settings → Tandoor reports that
  connections are unavailable.
- By default a Tandoor address must resolve only to public addresses. This
  keeps ordinary users from using the server to reach other machines on its
  network; it is not a control on administrators. To allow a host that
  resolves to a private address, add its exact host name (no `https://`,
  port or path) in **Administration → Tandoor**. Changes apply to the next
  Tandoor request.
- `TRACKER_TANDOOR_PRIVATE_HOSTS` (optional) also allows comma-separated host
  names from the server environment, e.g.
  `TRACKER_TANDOOR_PRIVATE_HOSTS=recipes.example.com,tandoor.lan`. These are
  shown read-only in Administration → Tandoor.

Restart the server after changing either variable. Changing
`TRACKER_AI_VAULT_KEY` makes saved Tandoor tokens unreadable, so users must
enter their tokens again.

## Connecting (each user)

1. In Tandoor, open Settings → API and create a token with read scope.
2. In the tracker, open Settings → Tandoor, enter the Tandoor address and the
   token, and choose **Connect**. The token is tested before it is saved and
   is never shown again. Leave the token blank later to keep it while changing
   the address.
3. Optionally tick **Check imported recipes for changes daily**.

### Caddy and other reverse proxies

- Use the final HTTPS address you see in the browser. Redirects are refused,
  so `http://` addresses or addresses that redirect elsewhere fail with a
  "redirected" message. Non-standard ports and path prefixes such as
  `https://example.com:8443/tandoor` work.
- If your Caddy host name resolves to a private address from the tracker's
  server (split DNS, or both on one LAN), an administrator must allow that
  host name in Administration → Tandoor. If it resolves to your public
  address, the router must support hairpin NAT.

## Importing

Create recipe shows **Import from Tandoor** once connected. Paste a Tandoor
recipe link (`…/recipe/42`, or `…/view/recipe/42` in Tandoor 1) or its ID, or
search your Tandoor and pick a result. No AI is used.

- Each ingredient keeps Tandoor's original line and recorded amount and unit.
  The review selects the matched food's portion for that unit (grams, ounces,
  metric volumes and named portions such as "slice"; kg, L and lb are scaled
  exactly). If the food has no such portion, the review says so and offers the
  serving-size lookup with that measure. No mass is guessed, and Tandoor's own
  unit conversions are not used.
- Section headers and ingredients without a food are skipped. Ingredients
  marked "no amount" (e.g. salt to taste) need an amount entered.
- When a Tandoor food has a USDA FDC ID that is in the local catalogue, that
  food is offered first.
- The recipe is saved only when you submit the review, with its Tandoor link.
  A Tandoor recipe that is already in your Library is not imported twice.

### Importing everything

Settings → Tandoor → **Import all from Tandoor** lists your Tandoor recipes
and queues those not yet in your Library. It saves nothing. Library →
Recipes then shows them under **To import from Tandoor** in the Tandoor card:

- **Review** opens Create recipe with that recipe's current Tandoor version in
  the usual import review. Saving it links it and removes it from the queue.
- **Skip** hides it. Running Import all again keeps skipped recipes hidden;
  **Requeue skipped** in Settings → Tandoor brings them back.
- Running Import all again adds new Tandoor recipes and drops queued ones
  that were deleted in Tandoor. Up to 5000 recipes are listed per run.
- Disconnecting Tandoor clears the queue.

## Changes in Tandoor

Library → Recipes shows a Tandoor panel when you have imported recipes. Daily
checks (if enabled) and **Check now** compare each recipe's ingredients,
amounts, units, notes, name and servings with the version you accepted.
Instructions, photos, keywords and ratings are ignored. Checks only warn:
nothing in your Library or diary changes. Recipes deleted in Tandoor are
listed as removed and their Library copies are kept. If Tandoor cannot be
reached, the check stops without changing any recipe's status and the error is
shown; daily checks retry the next day.

To update recipes:

1. Select changed recipes, choose whether approving should also update previous
   diary entries (off by default, as for recipe edits), and **Pull selected
   updates**. Your recipes stay in use, unchanged.
2. **Review update** opens the recipe editor with Tandoor's version. Lines
   whose text is unchanged keep your matched food and amount; new or changed
   lines need review; lines removed in Tandoor are listed and dropped;
   ingredients you added in the tracker are kept. The cooked yield is kept, so
   adjust it if the ingredients changed. The diary-history choice can still be
   changed.
3. **Approve Tandoor update** saves the recipe and accepts this version.
   **Keep current** accepts the version without changing the recipe; you are
   warned again only if it changes in Tandoor later.

## Limitations

- Tandoor links and pending updates are not included in JSON exports, backups
  or cross-account imports, and are not carried by sharing. A restored or
  shared recipe is an ordinary recipe; re-importing it from Tandoor creates a
  new linked recipe.
- The daily check interval is fixed.
- Resetting personal data keeps the Tandoor connection and its import queue.
