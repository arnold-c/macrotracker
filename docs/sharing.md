# Sharing foods and recipes

Select personal items in **Diary**, or use the selection checkboxes in
**Library → Custom foods / Recipes**, then choose **Share**. Pick one or more
usernames and choose **Share copies**. Copies appear immediately in each
recipient's Library; there is no inbox or acceptance step. Only enabled
accounts other than yourself are listed. Ordinary users can share without
administrator permissions.

## What is copied

- Selected custom foods and recipes, with fresh food, portion, recipe and
  ingredient IDs belonging to each recipient.
- All personal ingredients and nested recipes, including imported ingredient
  definitions and hidden nutrient snapshots when required. Shared reference
  foods (USDA/CNF/OFF) retain their catalogue IDs rather than being duplicated.
- Names, brands, aliases, nutrients, portions, barcodes, cooked/serving/item
  yields, nutrition basis, textual source amounts, notes, reference URLs and
  serving-conversion evidence. Exported recipe nutrition is preserved rather
  than recalculated from ingredients.
- An entry-only recipe variant shares the selected edited definition, not the
  original Library recipe. Its copy becomes an ordinary editable Library recipe.
- Cookbook photos only when **Include attached cookbook photos** is explicitly
  checked. This applies to nested recipes too; URL provenance is always kept.

Diary entries, logged quantities, last-used dates, usage counts, favourites,
barcode overrides, profiles, account credentials, and import staging/job/error
metadata are **not** copied. A new copy has no diary usage history. Photos are
not added retrospectively to a previously shared copy.

Catalogue and diary-only imported foods cannot be shared as top-level items.
A mixed Diary selection shares only its eligible personal foods and recipes.
A deleted top-level item cannot be shared, but retained dependencies used by
an active recipe are copied so its ingredients remain complete.

## Repeated sharing

An item is identified by its original food ID and recipient, not its name or
barcode. Re-sharing an existing copy skips it and reports a warning, even if
either person has renamed or edited it. Recipient edits are never overwritten.
A dependency shared earlier is reused in a newly shared recipe, with the same
warning; the new recipe retains the sender's stored nutrient profile, but
future explicit ingredient recalculation uses the recipient's ingredient
versions. Within one operation, repeated ingredients and repeated Diary
entries produce only one copy per definition per recipient.

If the recipient has deleted a previous copy, a later explicit share creates
a new copy rather than resurrecting the deleted row. Copies made through
personal JSON import are not considered prior shares. Later sender edits and
deletion never update or remove delivered copies.

## Storage and safety

`GET /api/v1/sharing/recipients` exposes only enabled users' IDs and usernames
inside the authenticated private app. `POST /api/v1/sharing` accepts
`food_ids`, `recipient_ids`, and an optional `include_photos` (default false).
The sender is always the verified session owner. Normal authentication,
mandatory-password-change and same-origin mutation protections apply.

A single immediate SQLite transaction validates recipients, checks every
referenced food's ownership, rejects cycles, and copies all recipients' graphs
atomically. Limits: 100 selected definitions, 20 recipients, 1,000 graph foods
and 32 dependency edges along any path. No partial deliveries remain after a
validation or database failure. Repeated concurrent shares cannot create two
copies for the same original and recipient.

Delivered definitions and their dependencies are ordinary recipient-owned
records and are included in personal backups. The instance-local
`shared_food_copies` bookkeeping is excluded from personal JSON exports; a
fresh-database JSON restore therefore loses prior-share detection, but the
restored foods/recipes remain self-contained. Whole-instance SQLite backups
retain the bookkeeping. There are no pending shares, remote revocation,
automatic updates, or published shared catalogue in this release.
