# Direct Library sharing with independent copies

## Purpose

Behavioral change: users can explicitly send custom foods and recipes to
other enabled accounts without sharing personal tracking history.

## Decision

Use direct delivery into selected recipients' Library, without preview/accept
queues or public links. This private instance intentionally exposes enabled
accounts' usernames to authenticated users. The verified session identifies
the sender; recipient IDs grant no read/write access to recipients' existing
personal data.

Copy the complete personal dependency graph under one immediate SQLite
transaction. Keep shared reference-catalogue IDs, generate new IDs for personal
definitions and all child records, and preserve stored recipe nutrition rather
than deriving it again. Reject foreign personal references, cycles and graphs
above the limits documented in `../sharing.md`. Entry-only variants (ADR 0009)
become independent editable Library recipes; their original-recipe link is not
copied. Internal nutrient snapshots remain hidden.

Stable `(recipient, original food ID)` bookkeeping detects repeated shares.
Skip an existing live copy with a warning; never overwrite recipient edits.
New recipes reuse previously delivered ingredient copies with a warning.
Deleted copies can be explicitly shared again under fresh IDs. Definitions
are deduplicated within each delivery, not merged by names or barcodes.

Photos require explicit inclusion consent and default to omitted, including
nested recipes. No usage history, favourites, barcode preferences, private
staging metadata or personal tracking records are copied.

## Consequences

- Sender edits/deletion cannot affect delivered definitions or diary snapshots.
- Reused recipient ingredients may differ from the sender's version. The new
  recipe retains its supplied nutrition until explicit recalculation; warnings
  explain that existing ingredient copies were reused without overwriting them.
- There is no serialized pending-share format: validation and copy operate on
  one consistent database snapshot, avoiding inbox/version/acceptance state.
- Copies survive personal backup/restore independently of the sender. Share
  bookkeeping is instance security/delivery metadata, outside personal JSON;
  fresh-database JSON recovery loses deduplication history. SQLite instance
  backups retain it.
- Published catalogues and update/merge/revocation workflows remain separate
  future features.
