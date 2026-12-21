# Scheduled JSON backups and disaster recovery

The server binary provides local maintenance commands. They run without
starting the HTTP server, signing in, loading AI credentials, or using
`pass-cli`. Access is controlled by the host's OS account and file permissions.
Run them as the OS user that owns the tracker database. Use the
`tracker-server` binary from a release (Homebrew puts it at
`$(brew --prefix)/bin/tracker-server`; a download unpacks it next to your
settings) or a source build (`target/release/tracker-server` after
`cargo build --release -p tracker-server --features web`). Keep that binary at
an absolute, stable path for scheduled jobs. With Homebrew, the database is
`$(brew --prefix)/var/macro-tracker/tracker.sqlite`; `brew upgrade` keeps the
binary's path.

These instructions configure a schedule; **no schedule is installed by the
application**, and no live database or private launch settings are changed.

For selective, cross-account copying rather than disaster recovery, use the
separate [personal JSON export/import](personal-data.md) in Settings. The
scheduled commands below retain original-owner recovery semantics.

## What JSON protects

The command uses the same snapshot-consistent JSON exporter as
**Settings → Export**. It includes:

- Diary entries and their historical nutrient snapshots, weigh-ins and
  logged/incomplete-day flags.
- Profile, preferences, goals/programs, frozen priors, targets and imported
  reference expenditure.
- Personal Library foods and recipes, ingredients, serving measures, barcodes,
  favourites, import staging, recipe variants, source text and saved provenance
  (including embedded cookbook photos).
- Catalogue foods referenced by diary entries, recipes or favourites, with
  their nutrients and portions. The rest of the large reference catalogues
  are not copied. **New backups can restore without catalogue downloads.**

JSON excludes login usernames/password hashes, browser sessions, AI API keys,
AI configuration/vault files, temporary logs and unsaved browser drafts/queues.
A recovered instance needs a new administrator bootstrap and reconfigured AI
settings. Keep your private launch configuration, vault/key and deployment
configuration separately in a secure backup if you need those too.

Older JSON exports omitted catalogue foods. They remain supported, but may
require the matching catalogue records to be reimported before restore. Make
and test a new backup after updating; old files cannot gain missing data.

## Make a backup now

Replace these example paths and `single-user` with your actual paths and
**existing data owner's ID**, not their login username. For the original
owner this is the bootstrap `TRACKER_USER_ID`; additional accounts have UUIDs
shown in **Administration → Accounts** or the backup's `user_id`. Schedule
separate commands/folders for each owner's personal JSON:

```sh
/absolute/path/tracker-server backup \
  --database '/absolute/path/data/spike.sqlite' \
  --user-id single-user \
  --output-dir '/absolute/path/private-backups/fitness'
```

The database must already exist and the owner must be present. The server can
remain running: a read transaction exports a consistent SQLite snapshot,
including when other connections write. Commands wait up to 30 seconds for
SQLite locks, then fail rather than publishing an incomplete backup.

Each successful run prints a unique UTC-timestamped `.json` filename
(`macro-tracker-…`; backups from before the rename are named
`fitness-tracker-…` and restore the same way). It writes
and syncs a same-directory temporary file before publishing without overwrite.
On Unix/macOS, new backup directories are mode `0700`, and files are `0600`.
Existing directory permissions are not changed. Protect existing directories
and the filesystem: JSON contains sensitive health information and is **not
encrypted**. Use an encrypted disk or encrypted off-host backup service.

Files are never automatically deleted. Monitor disk space and periodically
copy backups off the Mac mini; a directory on the same disk does not protect
against disk failure, theft or damage. Use a separate destination from the
live database and protect backups from other OS users.

## Choose a time, frequency and destination with cron

Generate a daily schedule, for example every night at **02:30**:

```sh
/absolute/path/tracker-server backup-cron \
  --database '/absolute/path/data/spike.sqlite' \
  --user-id single-user \
  --output-dir '/absolute/path/private-backups/fitness' \
  --time 02:30 --frequency daily
```

Or every Sunday at **03:15**:

```sh
/absolute/path/tracker-server backup-cron \
  --database '/absolute/path/data/spike.sqlite' \
  --user-id single-user \
  --output-dir '/absolute/path/private-backups/fitness' \
  --time 03:15 --frequency weekly --weekday 0
```

Weekdays are `0` Sunday through `6` Saturday. Time is 24-hour **host-local
time**, not the browser's time zone. Cron follows the host's DST rules, so
transition-hour runs may be skipped or repeated. Choose a time outside your
local DST transition hour if this matters. Filenames always use UTC.

The command prints one safely quoted cron line using the current executable's
absolute path. It does not edit your crontab. Copy it into the owning OS
user's crontab with:

```sh
crontab -e
```

Use `crontab -l` to review the installed schedule. To change time/frequency or
destination, regenerate the line and **replace** the old entry rather than
adding a duplicate. For other frequencies, edit the five standard cron fields
of the generated line, e.g. `0 */6 * * *` for every six hours, or
`30 2 1 * *` for 02:30 on the first of each month. Remove the line to disable.
Paths must be absolute; `~` and shell environment expansion are not supported
by the generator. Newlines and backslashes in paths/IDs are rejected; spaces,
apostrophes and percent signs are quoted/escaped. No application secret needs
to be placed in cron.

Test the `backup` command manually as that OS user before installing the
schedule. Cron has a minimal environment; it needs access to the binary,
database and destination. On macOS, grant the scheduler the required disk
access if using protected folders or external volumes. A sleeping/offline
Mac or unavailable destination means the run is missed; cron does not catch
up automatically. Use `launchd` with an equivalent `backup` command if you
need macOS-specific scheduling behaviour.

Do not discard errors with `2>/dev/null`. Configure cron mail or a protected
log destination and check that fresh, nonempty backups appear after scheduled
runs. An installed cron line alone is not proof that backups are running.

## Recover when the original instance is broken

If the current app still works, use **Settings → Import → Restore JSON backup**
(available to every user) to preview a JSON
backup and choose how to resolve conflicts. Browser restore preserves your
current credentials and merges data; it is not a password-reset operation.

Administrators can use **Administration → Restore** to choose another account
and restore that account's original-owner backup. Preview and confirmation
both require the current administrator password and recheck the live role/
session under the recovery write transaction. Changing the target clears the
review and conflict choices. Backup owner ID must match the selected account;
use portable import for cross-owner copying instead. Recovery never restores
credentials, sessions, permissions or AI configuration, nor creates accounts.

For total database loss, local recovery needs neither login nor a working
HTTP server:

1. Stop the tracker service. Preserve the old database directory (including
   SQLite `-wal`/`-shm` files) for investigation rather than deleting it.
2. Copy a known-good JSON backup onto the host. Use a current compatible
   tracker binary. Create an empty private destination directory if needed.
3. Restore into a **new, nonexistent database path**:

   ```sh
   /absolute/path/tracker-server restore-backup \
     --database '/absolute/path/recovery/tracker.sqlite' \
     --input '/absolute/path/private-backups/fitness/macro-tracker-TIMESTAMP-ID.json'
   ```

   The command validates the backup and applies the existing transactional
   restore logic to a temporary database. Only a successful restore is
   published. It refuses to overwrite any existing destination. The original
   backup's `user_id` is retained and printed. No existing data is reassigned.
4. Point `TRACKER_DATABASE` at the restored database and set `TRACKER_USER_ID`
   to that printed owner ID. Configure your usual `TRACKER_AUTH_ORIGIN` and
   supply a **new** `TRACKER_BOOTSTRAP_USERNAME` and
   `TRACKER_BOOTSTRAP_PASSWORD` through your private launch configuration.
5. Start the server, sign in, replace the temporary password, then remove the
   bootstrap values. See [authentication.md](authentication.md).
6. Check diary totals, weights, programs and Library details. Reconfigure AI
   settings and optionally reimport unused reference catalogues for broader
   food search. Update cron's database path if it changed, and make a new backup.

## Rehearse a restore without touching production

Run this on the Mac mini as the database's owning OS user. Production can
remain running throughout. Do not change `.env/server.env`, Caddy or cron.
Commands below assume you start in the repository directory and that your
owner ID is `single-user`; substitute the actual ID if different.

1. Build an up-to-date binary with the embedded browser UI:

   ```sh
   cargo build --release -p tracker-server --features web
   ```

   If frontend dependencies are missing, first run
   `corepack yarn --cwd web install`. Building does not launch the server.
2. Download a **new JSON export** from Settings → Export, or use a recent
   scheduled JSON backup. Create a private rehearsal directory:

   ```sh
   mkdir -m 700 restore-test
   ```

   Pick a different directory name if that one already exists. Do not create
   an empty SQLite file yourself: the destination file must not yet exist.
3. Restore, substituting the real backup filename:

   ```sh
   ./target/release/tracker-server restore-backup \
     --database "$PWD/restore-test/tracker.sqlite" \
     --input '/absolute/path/to/macro-tracker-backup.json'
   ```

   Success prints the restored path and original user ID. The JSON source and
   production database are unchanged. A validation failure does not publish
   a destination database. To repeat a rehearsal, choose another new path.
4. Launch the restored copy on **localhost port 3002**. The following uses
   Bash's hidden password prompt; if your shell is zsh, enter `bash` first.
   Run from the repository directory. Use the owner ID printed in step 3:

   ```sh
   (
     TEST_BINARY="$PWD/target/release/tracker-server"
     cd restore-test || exit
     unset TRACKER_AI_API_KEY TRACKER_AI_VAULT_KEY
     export TRACKER_AI_VAULT_PATH="$PWD/rehearsal-ai.age"
     export TRACKER_DATABASE="$PWD/tracker.sqlite"
     export TRACKER_USER_ID=single-user
     export TRACKER_LISTEN=127.0.0.1:3002
     export TRACKER_AUTH_ORIGIN=http://localhost:3002
     export TRACKER_AUTH_ALLOW_HTTP=true
     export TRACKER_BOOTSTRAP_USERNAME=restore-test-admin
     read -r -s -p 'Temporary test password (at least 12 characters): ' TRACKER_BOOTSTRAP_PASSWORD
     printf '\n'
     export TRACKER_BOOTSTRAP_PASSWORD
     "$TEST_BINARY"
   )
   ```

   The parentheses isolate settings from your normal shell. The password is
   not typed into a command or saved in shell history. The test vault path must
   be unused; clearing the AI keys, overriding that path and using the fresh
   working directory prevent loading or migrating the production vault. Do **not** use `cargo run-web` or
   `--with-pass-cli` here: those load your production private launch settings.
   Pending import reconstruction may report missing AI credentials in the
   test copy; it cannot spend tokens using your production keys.
5. On the Mac mini, open **http://localhost:3002** in a private browser window.
   Log in as `restore-test-admin` with the temporary password, then replace it
   when prompted. Your production login password is not restored from JSON.
   From another computer, use an SSH tunnel forwarding local port 3002 to the
   Mac mini's `127.0.0.1:3002`, then use that same localhost URL. Do not expose
   this HTTP test instance on the Tailnet or public interfaces.
6. Compare representative records with production: older and recent diary
   totals, serving quantities, historical nutrient snapshots, weigh-ins,
   goals/programs, preferences, favourites and recipes/provenance. Only used
   catalogue foods are restored, so broader food-search results may differ.
   AI settings and unsaved browser queues are intentionally absent.
7. Press **Ctrl+C** in the test server's terminal to stop only that instance.
   Keep or securely remove the sensitive rehearsal files afterwards. There
   is no reason to point production at this database or change your schedule.

The test database has its own new credentials after first startup. A later
launch ignores bootstrap values, so use the permanent test password you chose.
For a completely fresh rehearsal, restore again into another nonexistent path.

Tests cover local export/restore and data preservation; they do not validate
your host's cron, disk permissions, Caddy, or backup-storage reliability.
