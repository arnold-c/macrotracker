# Personal JSON export and import

Use **Settings → Export → Export personal data (JSON)** to download personal
records without credentials, sessions, account roles or AI settings. This is
separate from the original-owner JSON recovery backup and whole-instance
SQLite backups. Scheduled `backup` and `restore-backup` commands still use
original-owner recovery semantics; they do not reassign an account.

In **Settings → Import → Import personal JSON data**, choose the file and
categories, then preview before confirming:

- Diary entries, their recorded nutrient snapshots and day-completeness flags.
- Library foods, recipes, favourites, portions, nutrients and provenance.
- Weigh-ins (not weekly goal check-ins).
- Goals & Programs, frozen priors, saved check-in targets (with their
  accept/reject decisions) and imported targets and reference expenditure. Weight/expenditure charts are recalculated.
- Profile and preferences, separately selectable and off by default.

The destination is always the currently signed-in account, not the file's
original owner. Cross-account copies use destination-scoped stable UUIDs, so
reimporting the same source records is repeatable. Personal foods are never
matched just by name or barcode, never linked to another user's private rows
and never published to the shared catalogue. Referenced catalogue foods are
bundled as hidden private nutrient snapshots instead of changing shared data.

Selecting diary or recipes automatically includes required food/portion/nested
recipe dependencies, including hidden diary variants. If Library is not chosen,
new dependencies stay hidden; existing visible Library items are not hidden.
Historical nutrient snapshots and original timestamps/local dates/time zones
are retained. Background reconstruction queues and deleted top-level records
are not portable personal records. Full recovery backups retain those instead.

**Merge is the default.** Exact matches are skipped and shown in the summary;
matching records with different values require a decision. Choose Keep existing
or Use incoming per conflict, or explicitly choose a bulk policy. Missing
nutrient/ingredient/barcode child values are also reviewed before removing
obsolete values. Replacing a matching row does not clear an entire category or
remove unrelated diary history. Nothing is written while conflicts remain
undecided; the merge/removals commit atomically, with conflicts rechecked under
SQLite's write transaction. Concurrent edits may require another preview.

Goals & Programs retain their dated boundaries; importing a different history
must not silently truncate or resegment an existing program. Incompatible
intervals (including two open-ended programs) are rejected atomically. Import
other categories separately, or reconcile the program boundaries first. Matching
start dates still use the normal keep/replace review; compatible non-overlapping
archives can merge. Profile/preferences control future calculation defaults;
select Preferences if you need the original week-start setting for saved check-ins.

Program dates now come from canonical stored history, not display-only fixes.
The database migration anchors legacy placeholder starts to recorded coverage.
**Superseded goal versions** retain IDs, priors and saved targets, with
`superseded=1` and null start/end dates: they are configurations, not intervals.
They remain in exports so saved-target references can round-trip. With no
recorded data, a pending configuration has null dates and `superseded=0`;
copying one onto existing recorded data binds it to that account's coverage.

Personal import requires canonical program history with `superseded` metadata.
It does not infer dates, repair backwards intervals or convert old versions.
Export again from the upgraded source instance if Goals & Programs is rejected;
other categories may still be imported separately. Valid superseded versions
remain supported and retain their saved-target references.

The one-time database migration and original-owner recovery retain legacy
compatibility so older disaster-recovery backups remain usable. That repair is
not part of normal personal import. See
[program history repair](program-history-repair.md) for upgrade precautions.

Duplicate identity uses record IDs and existing natural keys (weigh-in timestamp
and time zone, program start date, saved-target week, etc.), not guesses from
food names. Two independently created manual diary entries with different IDs
are not automatically treated as duplicates merely because their times match.

Both `macro-tracker-personal-data-v1` exports and original-owner JSON recovery
backups can be selected for personal import, including files written before
the Macro Tracker rename (`fitness-tracker-*-v1` tags). Old files that omitted required
catalogue dependencies fail safely; create a new export instead. Files must
match the current schema or its supported additive legacy upgrades. Limit:
512 MiB and five million source rows; recipe graphs must be acyclic and bounded
to 32 levels. Protect JSON files as sensitive, unencrypted health information.

Importing another account's data does not delete or disable that account.
Account creation/administration is a separate feature in **Admin · Accounts**;
account roles and credentials never come from this file. Original-owner web
recovery is available to every user in **Settings → Import → Restore JSON
backup**, separately from personal import. Recovery requires the backup\'s
original owner ID to match the signed-in account; it never remaps ownership.
Test the import into a
rehearsal instance first and preserve a backup before choosing replacements.
