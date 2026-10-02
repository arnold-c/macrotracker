-- Canonical intervals; superseded configurations retain identity and targets,
-- but have no interval. NULL start means a configuration without dated evidence.
CREATE VIEW program_coverage AS
SELECT user_id, MIN(day) AS first_day FROM (
  SELECT user_id, local_date AS day FROM log_entries WHERE deleted_at IS NULL
  UNION ALL SELECT user_id, local_date FROM weigh_ins WHERE deleted_at IS NULL
  UNION ALL SELECT user_id, local_date FROM logged_days WHERE deleted_at IS NULL
) GROUP BY user_id;

CREATE TABLE goals_canonical (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id),
  rate_kg_week REAL NOT NULL,
  protein_g_kg REAL NOT NULL CHECK(protein_g_kg >= 0),
  fat_g_kg REAL NOT NULL CHECK(fat_g_kg >= 0),
  updated_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  deleted_at TEXT,
  rate_percent_week REAL,
  started_on TEXT CHECK(started_on IS NULL OR
    (length(started_on)=10 AND started_on > '0001-01-01'
     AND date(started_on,'+0 days') IS started_on)),
  prior_mean REAL CHECK(prior_mean > 0),
  prior_sd REAL CHECK(prior_sd > 0),
  ended_on TEXT CHECK(ended_on IS NULL OR
    (started_on IS NOT NULL AND length(ended_on)=10
     AND date(ended_on,'+0 days') IS ended_on AND ended_on >= started_on)),
  target_weight_kg REAL CHECK(target_weight_kg > 0),
  superseded INTEGER NOT NULL DEFAULT 0 CHECK(superseded IN (0,1)),
  CHECK(superseded=0 OR (started_on IS NULL AND ended_on IS NULL))
);

CREATE TEMP TABLE repaired_program_intervals (
  id TEXT PRIMARY KEY, started_on TEXT, ended_on TEXT, superseded INTEGER
);
-- FILL_CANONICAL_INTERVALS
-- The same evidence-based repair is used for legacy JSON recovery.
INSERT INTO goals_canonical
SELECT g.id,g.user_id,g.rate_kg_week,g.protein_g_kg,g.fat_g_kg,g.updated_at,g.deleted_at,
       g.rate_percent_week,r.started_on,g.prior_mean,g.prior_sd,r.ended_on,
       g.target_weight_kg,r.superseded
FROM goals g JOIN repaired_program_intervals r ON r.id=g.id;
DROP TABLE repaired_program_intervals;

DROP TABLE goals;
ALTER TABLE goals_canonical RENAME TO goals;
CREATE UNIQUE INDEX goals_program_start ON goals(user_id,started_on)
  WHERE deleted_at IS NULL AND superseded=0 AND started_on IS NOT NULL;
CREATE UNIQUE INDEX goals_active_configuration ON goals(user_id)
  WHERE deleted_at IS NULL AND superseded=0 AND ended_on IS NULL;

-- Check legacy histories as well as all subsequent writes for overlaps.
CREATE TEMP TABLE program_history_check(valid INTEGER CHECK(valid=1));
INSERT INTO program_history_check SELECT 0 FROM goals a JOIN goals b
  ON a.user_id=b.user_id AND a.id < b.id
  WHERE a.deleted_at IS NULL AND b.deleted_at IS NULL
    AND a.superseded=0 AND b.superseded=0
    AND (a.started_on IS NULL OR b.started_on IS NULL OR
      ((a.ended_on IS NULL OR b.started_on <= a.ended_on)
       AND (b.ended_on IS NULL OR a.started_on <= b.ended_on))) LIMIT 1;
DROP TABLE program_history_check;

CREATE TRIGGER goals_intervals_insert BEFORE INSERT ON goals
WHEN NEW.deleted_at IS NULL AND NEW.superseded=0 BEGIN
  SELECT RAISE(ABORT,'Program intervals overlap') WHERE EXISTS (
    SELECT 1 FROM goals g WHERE g.user_id=NEW.user_id AND g.id <> NEW.id
      AND g.deleted_at IS NULL AND g.superseded=0
      AND (g.started_on IS NULL OR NEW.started_on IS NULL OR
        ((g.ended_on IS NULL OR NEW.started_on <= g.ended_on)
         AND (NEW.ended_on IS NULL OR g.started_on <= NEW.ended_on))));
END;
CREATE TRIGGER goals_intervals_update BEFORE UPDATE ON goals
WHEN NEW.deleted_at IS NULL AND NEW.superseded=0 BEGIN
  SELECT RAISE(ABORT,'Program intervals overlap') WHERE EXISTS (
    SELECT 1 FROM goals g WHERE g.user_id=NEW.user_id AND g.id <> NEW.id
      AND g.deleted_at IS NULL AND g.superseded=0
      AND (g.started_on IS NULL OR NEW.started_on IS NULL OR
        ((g.ended_on IS NULL OR NEW.started_on <= g.ended_on)
         AND (NEW.ended_on IS NULL OR g.started_on <= NEW.ended_on))));
END;
