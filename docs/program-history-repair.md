# Canonical program history and upgrade

Earlier versions stored an undated goal with `started_on=0001-01-01` and
only substituted the first recorded day in dashboards. Superseding a goal
on its own start day could also leave an end before the start. Dashboards
skipped that empty interval, but JSON faithfully exported the invalid row.

The migration repairs **storage**, not just the display/export:

- Anchor a legacy start to the owner's earliest live diary, completeness
  or weigh-in date, matching the former dashboard coverage. Do not use
  another account's data or guess a creation date from `updated_at`.
- Retain an evidenced zero-day version with `superseded=1` and null
  start/end dates. Evidence is a retirement the day before its start
  and a valid, non-deleted successor with the same start date. The known
  legacy `0000-12-31` retirement marker is also a superseded version.
- A retired legacy version ending before any recorded coverage has no
  visible interval; retain it as a superseded configuration too.
- No evidence yet means a **pending configuration** with null dates,
  not a fake date. Its first recorded day binds its start. Without
  recorded data there is no program dashboard or estimate.
- Preserve every goal ID, numeric configuration, frozen prior, target
  weight, original update/deletion timestamp and saved-target reference.
  Superseded configurations remain in JSON as dependencies/history,
  but never participate in inference or program dashboards.
- Unknown malformed dates, duplicate live starts and overlapping
  histories fail the migration atomically rather than get resegmented.
  Such a database needs an individually reviewed repair, not guessed dates.

SQLite checks, unique indexes and interval triggers protect all subsequent
writers. Starting another program on the current start day is rejected;
editing its target weight updates that program instead. Date-boundary
replacements in restore are staged only inside their atomic transaction,
so compatible reviewed batches do not fail on temporary overlaps.

Both recovery and personal JSON export read this canonical storage.
Personal import requires canonical program metadata and never repairs old
or malformed program history. Use a new export from the upgraded source
instance. Other categories can still be imported without Goals & Programs.
Repeat import retains identity and references.

Only original-owner recovery of older JSON without `superseded` metadata
uses the migration's repair function, based on source coverage. This
compatibility is isolated from normal program queries and personal import;
current-format malformed intervals are rejected, not silently labelled legacy.

## Before upgrading the deployed instance

1. Stop the old server and retain a **whole SQLite snapshot** before
   starting the new binary. Do not use the new binary's `backup` command
   for this pre-upgrade snapshot: opening the database runs migrations.
   For example, with your actual absolute paths:

   ```sh
   umask 077
   sqlite3 /absolute/path/tracker.sqlite \
     ".backup '/absolute/path/private-backups/tracker-before-program-repair.sqlite'"
   ```

   The destination directory must already exist and be private. SQLite's
   backup command includes committed WAL data; copying only the main file
   while WAL files exist is not a safe substitute. This snapshot includes
   account credentials/sessions; protect it accordingly.
2. Rebuild and launch the new server using the **existing** database path,
   origin and secret configuration. Startup applies the migrations before
   accepting traffic. The goal-table rebuild and validation are transactional;
   foreign-key enforcement is restored before requests are served.
3. Check Goals & Programs, then create a **new personal JSON export**.
   Real programs have valid dates matching the dashboard. Superseded
   configurations have null dates and `superseded=1`, not backwards dates.
4. Rehearse preview/import into an isolated account or instance. Select
   Goals & Programs alone if other categories were already imported.

No automatic pre-upgrade backup or production database edit is performed
by development tests. The migration runs only when the rebuilt application
(or another new CLI command opening the database) is launched against it.
See [backups](backups.md) for recovery rehearsals and storage precautions.
