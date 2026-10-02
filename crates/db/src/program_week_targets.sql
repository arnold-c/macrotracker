-- A mid-week program restart must not overwrite the previous program's
-- confirmed targets for earlier days in the same calendar week.
CREATE TABLE targets_new (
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
  UNIQUE(user_id, goal_id, week_start)
);
INSERT INTO targets_new SELECT * FROM targets;
DROP TABLE targets;
ALTER TABLE targets_new RENAME TO targets;
