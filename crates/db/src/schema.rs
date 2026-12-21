//! Schema migrations, tracked with `PRAGMA user_version`.
//!
//! Conventions (ADR 0004): user-owned rows carry `user_id`, UUIDv7 text
//! ids, `updated_at` and a `deleted_at` tombstone. Reference foods from
//! USDA / CNF / Open Food Facts have a NULL `user_id`.

use rusqlite::{Connection, Result};

/// Each entry is one migration; never edit a released one, append.
pub const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE users (
  id         TEXT PRIMARY KEY,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE nutrients (
  key           TEXT PRIMARY KEY,
  name          TEXT NOT NULL,
  unit          TEXT NOT NULL,
  display_order INTEGER NOT NULL
);

-- `seq` is a stable integer key for the full-text index; `id` is the
-- public identifier.
CREATE TABLE foods (
  seq        INTEGER PRIMARY KEY,
  id         TEXT NOT NULL UNIQUE,
  user_id    TEXT REFERENCES users (id),
  source     TEXT NOT NULL
             CHECK (source IN ('usda', 'cnf', 'off', 'custom', 'recipe', 'import')),
  source_id  TEXT,
  name       TEXT NOT NULL,
  brand      TEXT,
  aliases    TEXT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at TEXT,
  UNIQUE (source, source_id)
);

CREATE TABLE food_nutrients (
  food_id         TEXT NOT NULL REFERENCES foods (id) ON DELETE CASCADE,
  nutrient_key    TEXT NOT NULL REFERENCES nutrients (key),
  amount_per_100g REAL NOT NULL CHECK (amount_per_100g >= 0),
  PRIMARY KEY (food_id, nutrient_key)
) WITHOUT ROWID;

CREATE TABLE portions (
  id               TEXT PRIMARY KEY,
  food_id          TEXT NOT NULL REFERENCES foods (id) ON DELETE CASCADE,
  name             TEXT NOT NULL,
  grams            REAL NOT NULL CHECK (grams > 0),
  is_label_serving INTEGER NOT NULL DEFAULT 0,
  position         INTEGER NOT NULL DEFAULT 0,
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at       TEXT
);
CREATE INDEX portions_by_food ON portions (food_id, position);

-- GTINs normalised to 14 digits.
CREATE TABLE barcodes (
  gtin    TEXT NOT NULL,
  food_id TEXT NOT NULL REFERENCES foods (id) ON DELETE CASCADE,
  PRIMARY KEY (gtin, food_id)
) WITHOUT ROWID;
CREATE INDEX barcodes_by_food ON barcodes (food_id);

CREATE VIRTUAL TABLE foods_fts USING fts5 (
  name, brand, aliases,
  content = 'foods', content_rowid = 'seq',
  tokenize = 'unicode61 remove_diacritics 2',
  prefix = '2 3'
);

CREATE TRIGGER foods_fts_insert AFTER INSERT ON foods BEGIN
  INSERT INTO foods_fts (rowid, name, brand, aliases)
  VALUES (new.seq, new.name, new.brand, new.aliases);
END;

CREATE TRIGGER foods_fts_delete AFTER DELETE ON foods BEGIN
  INSERT INTO foods_fts (foods_fts, rowid, name, brand, aliases)
  VALUES ('delete', old.seq, old.name, old.brand, old.aliases);
END;

CREATE TRIGGER foods_fts_update AFTER UPDATE OF name, brand, aliases ON foods BEGIN
  INSERT INTO foods_fts (foods_fts, rowid, name, brand, aliases)
  VALUES ('delete', old.seq, old.name, old.brand, old.aliases);
  INSERT INTO foods_fts (rowid, name, brand, aliases)
  VALUES (new.seq, new.name, new.brand, new.aliases);
END;
"#,
    r#"
-- User-owned state. Local dates are fixed at entry time, so travelling
-- cannot move a past entry across a midnight boundary.
CREATE TABLE preferences (
  user_id        TEXT PRIMARY KEY REFERENCES users(id),
  weight_unit    TEXT NOT NULL DEFAULT 'kg' CHECK (weight_unit IN ('kg', 'lb')),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT
);

CREATE TABLE weigh_ins (
  id             TEXT PRIMARY KEY,
  user_id        TEXT NOT NULL REFERENCES users(id),
  measured_at    TEXT NOT NULL,
  local_date     TEXT NOT NULL,
  time_zone      TEXT NOT NULL,
  kg             REAL NOT NULL CHECK (kg > 0),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT
);
CREATE INDEX weigh_ins_by_day ON weigh_ins(user_id, local_date);

CREATE TABLE recipes (
  id             TEXT PRIMARY KEY,
  user_id        TEXT NOT NULL REFERENCES users(id),
  food_id        TEXT NOT NULL UNIQUE REFERENCES foods(id),
  cooked_grams   REAL CHECK (cooked_grams > 0),
  servings       REAL CHECK (servings > 0),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT,
  CHECK (cooked_grams IS NOT NULL OR servings IS NOT NULL)
);
CREATE TABLE recipe_ingredients (
  id             TEXT PRIMARY KEY,
  recipe_id      TEXT NOT NULL REFERENCES recipes(id),
  food_id        TEXT NOT NULL REFERENCES foods(id),
  grams          REAL NOT NULL CHECK (grams > 0),
  position       INTEGER NOT NULL,
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT
);

CREATE TABLE log_entries (
  id             TEXT PRIMARY KEY,
  user_id        TEXT NOT NULL REFERENCES users(id),
  food_id        TEXT NOT NULL REFERENCES foods(id),
  portion_id     TEXT REFERENCES portions(id),
  quantity       REAL NOT NULL CHECK (quantity > 0),
  grams          REAL NOT NULL CHECK (grams > 0),
  eaten_at       TEXT NOT NULL,
  local_date     TEXT NOT NULL,
  time_zone      TEXT NOT NULL,
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT
);
CREATE INDEX log_entries_by_day ON log_entries(user_id, local_date);
CREATE TABLE log_nutrients (
  entry_id       TEXT NOT NULL REFERENCES log_entries(id) ON DELETE CASCADE,
  nutrient_key   TEXT NOT NULL REFERENCES nutrients(key),
  amount         REAL NOT NULL CHECK (amount >= 0),
  PRIMARY KEY (entry_id, nutrient_key)
) WITHOUT ROWID;

CREATE TABLE logged_days (
  user_id        TEXT NOT NULL REFERENCES users(id),
  local_date     TEXT NOT NULL,
  complete       INTEGER NOT NULL CHECK (complete IN (0, 1)),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT,
  PRIMARY KEY (user_id, local_date)
) WITHOUT ROWID;

CREATE TABLE goals (
  id             TEXT PRIMARY KEY,
  user_id        TEXT NOT NULL REFERENCES users(id),
  rate_kg_week   REAL NOT NULL,
  protein_g_kg   REAL NOT NULL CHECK (protein_g_kg >= 0),
  fat_g_kg       REAL NOT NULL CHECK (fat_g_kg >= 0),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT
);
CREATE TABLE targets (
  id             TEXT PRIMARY KEY,
  user_id        TEXT NOT NULL REFERENCES users(id),
  goal_id        TEXT NOT NULL REFERENCES goals(id),
  week_start     TEXT NOT NULL,
  calories       REAL NOT NULL CHECK (calories > 0),
  protein_g      REAL NOT NULL CHECK (protein_g >= 0),
  fat_g          REAL NOT NULL CHECK (fat_g >= 0),
  carbohydrate_g REAL NOT NULL CHECK (carbohydrate_g >= 0),
  fibre_g        REAL NOT NULL CHECK (fibre_g >= 0),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at     TEXT,
  UNIQUE(user_id, week_start)
);
"#,
    r#"
CREATE TABLE profiles (
  user_id         TEXT PRIMARY KEY REFERENCES users(id),
  formula_sex     TEXT NOT NULL CHECK (formula_sex IN ('male', 'female')),
  birth_date      TEXT NOT NULL,
  height_cm       REAL NOT NULL CHECK (height_cm > 0),
  activity_factor REAL NOT NULL CHECK (activity_factor > 0),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  deleted_at      TEXT
);
"#,
    r#"
-- Identity of a row within a historical import. NULL for manual logs.
ALTER TABLE log_entries ADD COLUMN import_key TEXT;
CREATE UNIQUE INDEX log_entries_import_key ON log_entries(user_id, import_key)
  WHERE import_key IS NOT NULL;
"#,
    r#"
-- MacroFactor expresses goal pace as a percentage of current body
-- weight per week. Keep that mode instead of freezing it to kg/week.
ALTER TABLE goals ADD COLUMN rate_percent_week REAL;
"#,
    r#"
-- MacroFactor exports weekday-specific program targets, sometimes
-- multiple values within one week. Preserve them separately from our
-- Monday check-in target history rather than flattening them.
CREATE TABLE historical_targets (
  user_id          TEXT NOT NULL REFERENCES users(id),
  program_date     TEXT NOT NULL,
  weekday          INTEGER NOT NULL CHECK (weekday BETWEEN 0 AND 6),
  calories         REAL NOT NULL CHECK (calories > 0),
  fat_g            REAL NOT NULL CHECK (fat_g >= 0),
  protein_g        REAL NOT NULL CHECK (protein_g >= 0),
  carbohydrate_g   REAL NOT NULL CHECK (carbohydrate_g >= 0),
  expenditure_kcal REAL CHECK (expenditure_kcal > 0),
  PRIMARY KEY(user_id, program_date, weekday)
) WITHOUT ROWID;
"#,
    r#"
-- Record the FDC dataset rather than guessing branded status from
-- availability of a brand or barcode. NULL for previously imported rows.
ALTER TABLE foods ADD COLUMN catalogue TEXT
  CHECK (catalogue IN ('common', 'branded'));
"#,
    r#"
-- A new program begins a fresh expenditure inference; legacy/imported
-- goals retain access to historical data and use the profile prior.
ALTER TABLE goals ADD COLUMN started_on TEXT NOT NULL DEFAULT '0001-01-01';
ALTER TABLE goals ADD COLUMN prior_mean REAL CHECK (prior_mean > 0);
ALTER TABLE goals ADD COLUMN prior_sd REAL CHECK (prior_sd > 0);
CREATE TABLE reference_expenditure (
  user_id TEXT NOT NULL REFERENCES users(id),
  local_date TEXT NOT NULL,
  kcal REAL NOT NULL CHECK (kcal > 0),
  PRIMARY KEY(user_id, local_date)
) WITHOUT ROWID;
"#,
    r#"
CREATE TABLE favorite_foods (
  user_id TEXT NOT NULL REFERENCES users(id),
  food_id TEXT NOT NULL REFERENCES foods(id),
  PRIMARY KEY(user_id, food_id)
) WITHOUT ROWID;
"#,
    r#"
ALTER TABLE preferences ADD COLUMN week_start TEXT NOT NULL DEFAULT 'monday'
  CHECK (week_start IN ('monday', 'sunday'));
"#,
    "ALTER TABLE recipes ADD COLUMN export_notes TEXT NOT NULL DEFAULT '';",
    "CREATE INDEX log_entries_food_usage ON log_entries(user_id,food_id,eaten_at DESC) WHERE deleted_at IS NULL;",
    r#"
ALTER TABLE goals ADD COLUMN ended_on TEXT;
-- Old code soft-deleted superseded programs, not their underlying data.
UPDATE goals SET ended_on = COALESCE(
  (SELECT date(MIN(next.started_on), '-1 day') FROM goals next
   WHERE next.user_id=goals.user_id AND next.started_on > goals.started_on),
  substr(deleted_at,1,10)) WHERE deleted_at IS NOT NULL;
UPDATE goals SET deleted_at=NULL WHERE ended_on IS NOT NULL;
CREATE TABLE default_program_priors (
  user_id TEXT PRIMARY KEY REFERENCES users(id),
  mean REAL NOT NULL CHECK(mean > 0),
  sd REAL NOT NULL CHECK(sd > 0)
);
"#,
    r#"
ALTER TABLE foods ADD COLUMN library_hidden INTEGER NOT NULL DEFAULT 0;
ALTER TABLE recipes ADD COLUMN nutrition_basis TEXT NOT NULL DEFAULT 'ingredients'
  CHECK(nutrition_basis IN ('exported','ingredients'));
UPDATE recipes SET nutrition_basis='exported' WHERE EXISTS (
  SELECT 1 FROM recipe_ingredients i JOIN foods f ON f.id=i.food_id
  WHERE i.recipe_id=recipes.id AND i.deleted_at IS NULL
    AND f.source='import' AND f.source_id IS NULL
    AND f.name LIKE 'Exported nutrient snapshot:%'
);
UPDATE foods SET library_hidden=1 WHERE source='import' AND source_id IS NULL
  AND name LIKE 'Exported nutrient snapshot:%';
CREATE TABLE library_imports (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id),
  food_id TEXT REFERENCES foods(id),
  category TEXT NOT NULL CHECK(category IN ('recipe','custom','import')),
  name TEXT NOT NULL,
  payload TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('pending','running','needs_review','ready','dismissed')),
  error TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE(user_id,category,name)
);
CREATE INDEX library_imports_queue ON library_imports(state,updated_at);
"#,
    r#"
-- Workbook instructions, descriptions and times are not kept; only ingredient text.
UPDATE recipes SET export_notes=substr(export_notes,1,instr(export_notes,char(10)||'Step ')-1)
  WHERE instr(export_notes,char(10)||'Step ')>0;
UPDATE recipes SET export_notes=substr(export_notes,1,instr(export_notes,char(10)||'Description: ')-1)
  WHERE instr(export_notes,char(10)||'Description: ')>0;
UPDATE recipes SET export_notes=substr(export_notes,1,instr(export_notes,char(10)||'Preparation Time')-1)
  WHERE instr(export_notes,char(10)||'Preparation Time')>0;
UPDATE recipes SET export_notes=substr(export_notes,1,instr(export_notes,char(10)||'Cooking Time')-1)
  WHERE instr(export_notes,char(10)||'Cooking Time')>0;
UPDATE recipes SET export_notes='' WHERE export_notes LIKE 'Description: %' OR export_notes LIKE 'Step %';
UPDATE library_imports SET payload=json_set(payload,'$.notes',
  CASE WHEN json_extract(payload,'$.ingredients')<>'' THEN 'Ingredients: '||json_extract(payload,'$.ingredients') ELSE '' END)
  WHERE json_valid(payload) AND json_type(payload,'$.notes') IS NOT NULL;
"#,
    r#"
ALTER TABLE recipes ADD COLUMN item_label TEXT;
ALTER TABLE recipes ADD COLUMN item_count REAL CHECK (item_count > 0);
"#,
    r#"
ALTER TABLE recipes ADD COLUMN import_source TEXT;
ALTER TABLE recipe_ingredients ADD COLUMN source_text TEXT NOT NULL DEFAULT '';
ALTER TABLE recipe_ingredients ADD COLUMN source_grams REAL CHECK (source_grams >= 0);
"#,
    r#"
ALTER TABLE recipes ADD COLUMN reference_url TEXT;
"#,
    r#"
ALTER TABLE goals ADD COLUMN target_weight_kg REAL CHECK (target_weight_kg > 0);
"#,
    r#"
-- Original researched equivalence; food edits preserve this read-only evidence.
ALTER TABLE foods ADD COLUMN portion_reference TEXT;
"#,
    r#"
-- Immutable entry-only recipe variants are hidden foods, not Library edits.
ALTER TABLE recipes ADD COLUMN original_recipe_food_id TEXT REFERENCES foods(id);
"#,
    r#"
-- Credentials and sessions are instance security state, not user-export data.
-- Retain the existing user ID so diary/Library ownership and backups survive.
CREATE TABLE auth_accounts (
  user_id TEXT PRIMARY KEY REFERENCES users(id),
  username TEXT NOT NULL UNIQUE COLLATE NOCASE,
  password_hash TEXT NOT NULL,
  must_change_password INTEGER NOT NULL DEFAULT 1 CHECK(must_change_password IN (0,1)),
  is_admin INTEGER NOT NULL DEFAULT 0 CHECK(is_admin IN (0,1)),
  disabled INTEGER NOT NULL DEFAULT 0 CHECK(disabled IN (0,1)),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TABLE auth_sessions (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES auth_accounts(user_id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX auth_sessions_user ON auth_sessions(user_id);
CREATE INDEX auth_sessions_expiry ON auth_sessions(expires_at);
"#,
    include_str!("program_history.sql"),
    include_str!("program_coverage.sql"),
    r#"
-- Stable share identity, independent of food names, barcodes and later edits.
CREATE TABLE shared_food_copies (
  recipient_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  source_food_id TEXT NOT NULL REFERENCES foods(id) ON DELETE CASCADE,
  copy_food_id TEXT NOT NULL REFERENCES foods(id) ON DELETE CASCADE,
  PRIMARY KEY(recipient_id, source_food_id)
) WITHOUT ROWID;
"#,
    include_str!("program_week_targets.sql"),
    "ALTER TABLE preferences ADD COLUMN diary_show_all_hours INTEGER NOT NULL DEFAULT 0
     CHECK (diary_show_all_hours IN (0, 1));",
    "ALTER TABLE preferences ADD COLUMN diary_start_hour INTEGER NOT NULL DEFAULT 0
     CHECK (diary_start_hour BETWEEN 0 AND 23);
     ALTER TABLE preferences ADD COLUMN diary_end_hour INTEGER NOT NULL DEFAULT 23
     CHECK (diary_end_hour BETWEEN 0 AND 23);",
    "ALTER TABLE preferences ADD COLUMN diary_show_all_hours_mobile INTEGER
     CHECK (diary_show_all_hours_mobile IN (0, 1));
     UPDATE preferences SET diary_show_all_hours_mobile=diary_show_all_hours;",
    "CREATE TABLE hidden_search_foods (
       user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
       food_id TEXT NOT NULL REFERENCES foods(id) ON DELETE CASCADE,
       PRIMARY KEY(user_id, food_id)
     ) WITHOUT ROWID;",
    r#"
-- A weekly check-in decision keeps the suggestion and the targets in effect
-- before it. Earlier confirmations have no recorded decision.
ALTER TABLE targets ADD COLUMN decision TEXT CHECK (decision IN ('accepted', 'rejected'));
ALTER TABLE targets ADD COLUMN decided_on TEXT;
ALTER TABLE targets ADD COLUMN suggested_calories REAL CHECK (suggested_calories > 0);
ALTER TABLE targets ADD COLUMN suggested_protein_g REAL CHECK (suggested_protein_g >= 0);
ALTER TABLE targets ADD COLUMN suggested_fat_g REAL CHECK (suggested_fat_g >= 0);
ALTER TABLE targets ADD COLUMN suggested_carbohydrate_g REAL CHECK (suggested_carbohydrate_g >= 0);
ALTER TABLE targets ADD COLUMN previous_calories REAL CHECK (previous_calories > 0);
ALTER TABLE targets ADD COLUMN previous_protein_g REAL CHECK (previous_protein_g >= 0);
ALTER TABLE targets ADD COLUMN previous_fat_g REAL CHECK (previous_fat_g >= 0);
ALTER TABLE targets ADD COLUMN previous_carbohydrate_g REAL CHECK (previous_carbohydrate_g >= 0);
"#,
    // The web app's colour schemes: an opaque JSON document it validates itself.
    "ALTER TABLE preferences ADD COLUMN colour_schemes TEXT
     CHECK (colour_schemes IS NULL OR
       (json_valid(colour_schemes) AND length(colour_schemes) <= 65536));",
    r#"
-- One Tandoor connection per user (ADR 0012). The token is sealed by the
-- server and bound to the user; like passwords it is instance state, never
-- part of personal exports.
CREATE TABLE tandoor_connections (
  user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  base_url TEXT NOT NULL,
  sealed_token TEXT NOT NULL,
  watch INTEGER NOT NULL DEFAULT 0 CHECK (watch IN (0, 1)),
  checked_at TEXT,
  check_error TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
"#,
    r#"
-- A Library recipe imported from Tandoor, with the fingerprint of the
-- Tandoor version the user accepted. One live link per Tandoor recipe.
CREATE TABLE tandoor_links (
  food_id TEXT PRIMARY KEY REFERENCES foods(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  tandoor_id INTEGER NOT NULL CHECK (tandoor_id > 0),
  fingerprint TEXT NOT NULL,
  UNIQUE (user_id, tandoor_id)
);
"#,
    r#"
-- Last change check: whether Tandoor's version still matches the accepted one.
ALTER TABLE tandoor_links ADD COLUMN state TEXT NOT NULL DEFAULT 'current'
  CHECK (state IN ('current', 'changed', 'removed'));
ALTER TABLE tandoor_links ADD COLUMN checked_at TEXT;
"#,
    r#"
-- A manually pulled Tandoor version awaiting review. The Library recipe is
-- unchanged until the user approves it; revise_history is the pull's choice.
CREATE TABLE tandoor_updates (
  id TEXT PRIMARY KEY,
  food_id TEXT NOT NULL UNIQUE REFERENCES tandoor_links(food_id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  fingerprint TEXT NOT NULL,
  proposal TEXT NOT NULL CHECK (json_valid(proposal)),
  revise_history INTEGER NOT NULL CHECK (revise_history IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
"#,
    r#"
-- Instance-wide host names an administrator allows to resolve to private
-- addresses for Tandoor connections (ADR 0012).
CREATE TABLE tandoor_private_hosts (host TEXT PRIMARY KEY) WITHOUT ROWID;
"#,
    r#"
-- Tandoor recipes queued by bulk import for one-by-one review. Nothing is
-- saved to the Library until a queued recipe is reviewed and saved.
CREATE TABLE tandoor_imports (
  user_id TEXT NOT NULL REFERENCES tandoor_connections(user_id) ON DELETE CASCADE,
  tandoor_id INTEGER NOT NULL CHECK (tandoor_id > 0),
  name TEXT NOT NULL,
  skipped INTEGER NOT NULL DEFAULT 0 CHECK (skipped IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  PRIMARY KEY (user_id, tandoor_id)
) WITHOUT ROWID;
"#,
];

/// Applies every migration newer than the database's `user_version`.
pub fn migrate(conn: &mut Connection) -> Result<()> {
    let current: usize = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        // SQLite's documented table-rebuild procedure temporarily disables FK
        // enforcement outside the transaction. Retain/check all child rows and
        // restore the original setting on success or rollback, before traffic.
        let rebuild = *sql == include_str!("program_history.sql");
        let foreign_keys: bool = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
        if rebuild {
            conn.pragma_update(None, "foreign_keys", false)?;
        }
        let result = (|| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            if rebuild {
                let (before, after) = sql
                    .split_once("-- FILL_CANONICAL_INTERVALS")
                    .expect("program migration marker");
                tx.execute_batch(before)?;
                repair_program_intervals(&tx)?;
                tx.execute_batch(after)?;
            } else {
                tx.execute_batch(sql)?;
            }
            if rebuild
                && tx
                    .prepare("PRAGMA foreign_key_check")?
                    .query([])?
                    .next()?
                    .is_some()
            {
                return Err(rusqlite::Error::InvalidParameterName(
                    "Program migration would break saved-target references".into(),
                ));
            }
            tx.pragma_update(None, "user_version", index + 1)?;
            tx.commit()
        })();
        if rebuild {
            conn.pragma_update(None, "foreign_keys", foreign_keys)?;
        }
        result?;
    }
    Ok(())
}

fn repair_program_intervals(conn: &Connection) -> Result<()> {
    let intervals = conn
        .prepare(
            "SELECT g.id,g.started_on,g.ended_on,c.first_day,
        EXISTS(SELECT 1 FROM goals successor WHERE successor.user_id=g.user_id
          AND successor.id <> g.id AND successor.started_on=g.started_on
          AND successor.deleted_at IS NULL
          AND (successor.ended_on IS NULL OR successor.ended_on >= successor.started_on))
        FROM goals g LEFT JOIN program_coverage c ON c.user_id=g.user_id",
        )?
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, bool>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>>>()?;
    for (id, start, end, first, successor) in intervals {
        let (start, end, superseded) = crate::program_history::repair_legacy_interval(
            start.as_deref(),
            end.as_deref(),
            first.as_deref(),
            successor,
        );
        conn.execute(
            "INSERT INTO repaired_program_intervals VALUES (?1,?2,?3,?4)",
            rusqlite::params![id, start, end, superseded],
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "program_history_tests.rs"]
mod program_history_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_recovers_previously_superseded_programs() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in MIGRATIONS.iter().take(12) {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 12).unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user');
            INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd,deleted_at)
            VALUES ('old','user',0,1.5,0.8,'2026-01-01',2400,480,'2026-02-01T12:00:00Z'),
                   ('new','user',0,1.5,0.8,'2026-01-20',2500,500,NULL);").unwrap();
        migrate(&mut conn).unwrap();
        let programs = crate::programs::timeline(&conn, "user", "2026-02-01").unwrap();
        assert_eq!(programs.len(), 2);
        assert_eq!(programs[0].ended_on.as_deref(), Some("2026-01-19"));
        assert_eq!(programs[0].goal.as_ref().unwrap().prior_mean, Some(2400.0));
        assert_eq!(
            crate::goals::current(&conn, "user").unwrap().unwrap().id,
            "new"
        );
        migrate(&mut conn).unwrap();
        assert_eq!(
            crate::programs::timeline(&conn, "user", "2026-02-01")
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn program_week_target_migration_preserves_existing_rows_and_foreign_keys() {
        let mut conn = Connection::open_in_memory().unwrap();
        let previous = MIGRATIONS.len() - 1;
        for sql in &MIGRATIONS[..previous] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        conn.pragma_update(None, "user_version", previous).unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user');
            INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,ended_on)
            VALUES ('old','user',0,1.5,0.8,'2026-01-01','2026-01-06'),
                   ('new','user',0,1.5,0.8,'2026-01-07',NULL);
            INSERT INTO targets(id,user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g,updated_at,deleted_at)
            VALUES ('saved','user','old','2026-01-05',2400,120,64,336,33,'2026-01-05T12:00:00Z','2026-01-06T12:00:00Z');").unwrap();
        migrate(&mut conn).unwrap();
        let row: (String, f64, String, String) = conn
            .query_row(
                "SELECT id,calories,updated_at,deleted_at FROM targets",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "saved".into(),
                2400.0,
                "2026-01-05T12:00:00Z".into(),
                "2026-01-06T12:00:00Z".into()
            )
        );
        crate::goals::check_in(
            &conn,
            &crate::goals::CheckInInput {
                as_of: "2026-01-07",
                ..crate::goals::CheckInInput::boundary("user", "2026-01-05", 2500.0, 80.0)
            },
        )
        .unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM targets", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert!(
            conn.prepare("PRAGMA foreign_key_check")
                .unwrap()
                .query([])
                .unwrap()
                .next()
                .unwrap()
                .is_none()
        );
        migrate(&mut conn).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM targets", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
}
