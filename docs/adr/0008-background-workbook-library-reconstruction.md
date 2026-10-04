# Batch workbook imports reconstruct recipes asynchronously

## Purpose

Behavioral change: repair legacy user-imported foods on workbook re-import,
make all user-owned foods manageable in Library, and reconstruct workbook
recipe ingredients without requiring confirmation for every recipe.

## Decision

A MacroFactor workbook has a dedicated library step. Its Recipes and Custom
Foods sheets create foods in their actual `recipe` and `custom` categories.
Diary-only food reconstructions remain `import`. Reference USDA, CNF and OFF
foods are excluded from editable Library lists. Internal exported nutrient
snapshot ingredients are also excluded from Library and catalogue search.

Match legacy definitions by trimmed, case-insensitive name within the user.
A unique legacy import is promoted in place, retaining its ID, historical
portions and diary nutrient snapshots. Multiple matches and collisions with
independently created custom foods/recipes go to staging, never a guessed
merge. Re-import leaves completed edits and deletion tombstones alone.
Re-import is the repair mechanism; the original workbook is required because
diary snapshots do not contain the ingredient list and instructions.

Invalid workbook library rows are retained in a durable staging table with
original row JSON and a readable error. Missing masses and quantities can be
corrected inline; advanced corrections can edit the exported row JSON.
Library shows attention totals for each source category immediately, without
requiring navigation into category subpages. Pending/running work is counted
separately from items needing attention.

A single background worker claims one recipe at a time in a short database
transaction. No lock is held during AI calls. It uses the existing Describe
parser, task credentials, shared fallback and optional food classifier.
Catalogue-ranked matches are used when no classifier selection is available;
these are explicitly flagged for review. Unsupported/ambiguous portions are
not assigned invented gram weights. A missing match, invalid model proposal,
missing credential or other failure stops in staging. Retrying is explicit,
not an unlimited paid retry loop. Interrupted running work resumes on server
restart. Restoring a backup normalizes running work to pending.

This is a deliberate exception to ADR 0006's per-result confirmation rule:
the user authorizes the batch import once. AI reconstruction may save recipe
ingredients, but cannot create diary entries or change the recipe's known
nutrition. All automatically reconstructed recipes remain in staging until
reviewed/saved through the recipe editor. Editing or deleting while an AI
call is in flight takes precedence over its late result.

Exported recipe nutrition stays authoritative until an explicit editor
checkbox switches to ingredient-calculated nutrition. Correcting ingredients
alone does not change it; changing cooked yield rescales the per-100g profile
while retaining exported whole-recipe totals. Original instructions and
ingredient text remain available regardless of nutrition basis. Diary history
changes only through the existing explicit history-recalculation option.

Deletion uses tombstones, removes the food from Library and future searches,
and cancels its staging work. Existing diary entries and nutrition snapshots
are preserved. The same editor supports user-owned `import` foods without
turning them into custom foods merely because they were edited.

## Browser upload retention (implementation amendment)

Browser preview/confirmation shares the importer's borrowed workbook readers
and category ordering with the CLI. Preview returns a short-lived,
owner/database-scoped workbook ID rather than serializing bytes through the
browser. Confirmation leases the retained upload; overlap is rejected and
sequential retries retain existing identity/tombstone rules. Restart or expiry
requires uploading again. This ephemeral memory is distinct from the durable
Library reconstruction queue above, and category commits remain independent.
The raw-workbook confirmation contract was intentionally replaced with this
ID contract; resource limits and retry/expiry details are documented in
[MacroFactor import review](../macrofactor-import.md).

## Consequences

- Batch import no longer waits for every provider call or every recipe review.
- Background work and its payloads are included in user backups and reset.
- A crash after a paid AI request but before saving may repeat that request
  after restart; the queue is durable, not an exactly-once provider protocol.
- Describe's existing twenty-item response limit still applies. Long recipes
  or unavailable portion weights may need manual correction.
- No live provider confidence score is treated as a calibrated guarantee.
- Ambiguous legacy duplicates require resolution in Library before retrying.
