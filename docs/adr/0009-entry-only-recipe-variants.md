# One-time diary recipe edits use immutable hidden variants

## Purpose

Behavioral change: let a logged recipe's ingredient quantities be changed or
removed without changing its Library definition or other diary entries.

## Decision

A row tap opens one inline amount editor; a second tap discards unsaved
changes. Recipe rows also link to their original Library recipe and offer a
separate **One-time edit**. Ingredient amounts start at the logged serving,
not the entire batch, and use the normal quantity/portion picker. At least
one ingredient must remain. Saving recalculates this entry's nutrition from
its ingredients; exported nutrition is not retained for the edited variant.
The UI states this distinction explicitly (ADR 0008).

Save creates a new recipe food marked `library_hidden`, linking back through
`recipes.original_recipe_food_id` to the original Library food. The existing
log entry is repointed to this food, preserving its ID, timestamp and local
day while replacing its nutrient snapshot. Creation and repointing occur in
one transaction. Library and search exclude these foods. Generic recipe
updates reject variants, which are immutable: subsequent one-time edits
create another variant rather than changing a food already referenced by a
copy or a nested recipe.

Recipe ingredients are raw masses while recipe yield is cooked mass. Scale
initial ingredients by `logged mass / cooked yield`, then retain that serving's
raw-to-cooked ratio when quantities change. A variant has one serving and its
new cooked mass, and the entry initially uses direct grams. Future amount
edits scale its nutrient snapshot and ingredient quantities as usual.

The shared **Create recipe from items** actions offer a choice:

- Keep selected recipes (including saved variants) as single ingredients.
- Recursively expand them into underlying ingredients at the logged amount.

Expansion preserves the selected entries' total cooked mass as the new draft
yield, rather than substituting the sum of raw ingredient masses. Recipe
cycles, excessive nesting and unavailable ingredient lists are errors, not
silently dropped foods. The draft is reviewed and saved through the normal
recipe page; creating it does not change the source diary entries.

## Consequences

- Variants, ingredient amounts, provenance links and nutrition survive normal
  user backup/restore; legacy recipe backups default the new link to NULL.
- Copies and nested ingredients keep the exact saved variant even when the
  originating diary entry is edited again.
- A variant retains ingredient food references and quantities, not historical
  copies of every underlying food definition. A later one-time recalculation
  uses those foods' current nutrition; the existing variant's food nutrients
  and the diary nutrient snapshot are not implicitly recalculated.
- Cooking loss is estimated using the original raw-to-cooked ratio. There is
  no separate cooked-yield input in the diary editor.
- Unreferenced old variants are retained, not garbage-collected, so backups
  and history do not lose previously referenced definitions.
