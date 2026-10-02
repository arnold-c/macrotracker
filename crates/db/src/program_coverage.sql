-- Bind a pending configuration to its first recorded coverage, not a sentinel.
CREATE TRIGGER goals_coverage_insert AFTER INSERT ON goals
WHEN NEW.started_on IS NULL AND NEW.superseded=0 AND NEW.deleted_at IS NULL BEGIN
  UPDATE goals SET started_on=(SELECT first_day FROM program_coverage WHERE user_id=NEW.user_id)
    WHERE id=NEW.id;
END;
CREATE TRIGGER log_entries_program_coverage AFTER INSERT ON log_entries BEGIN
  UPDATE goals SET started_on=(SELECT first_day FROM program_coverage WHERE user_id=NEW.user_id)
    WHERE user_id=NEW.user_id AND started_on IS NULL AND superseded=0 AND deleted_at IS NULL;
END;
CREATE TRIGGER weigh_ins_program_coverage AFTER INSERT ON weigh_ins BEGIN
  UPDATE goals SET started_on=(SELECT first_day FROM program_coverage WHERE user_id=NEW.user_id)
    WHERE user_id=NEW.user_id AND started_on IS NULL AND superseded=0 AND deleted_at IS NULL;
END;
CREATE TRIGGER logged_days_program_coverage AFTER INSERT ON logged_days BEGIN
  UPDATE goals SET started_on=(SELECT first_day FROM program_coverage WHERE user_id=NEW.user_id)
    WHERE user_id=NEW.user_id AND started_on IS NULL AND superseded=0 AND deleted_at IS NULL;
END;
CREATE TRIGGER log_entries_program_coverage_update AFTER UPDATE ON log_entries BEGIN
  UPDATE goals SET started_on=(SELECT first_day FROM program_coverage WHERE user_id=NEW.user_id)
    WHERE user_id=NEW.user_id AND started_on IS NULL AND superseded=0 AND deleted_at IS NULL;
END;
CREATE TRIGGER weigh_ins_program_coverage_update AFTER UPDATE ON weigh_ins BEGIN
  UPDATE goals SET started_on=(SELECT first_day FROM program_coverage WHERE user_id=NEW.user_id)
    WHERE user_id=NEW.user_id AND started_on IS NULL AND superseded=0 AND deleted_at IS NULL;
END;
CREATE TRIGGER logged_days_program_coverage_update AFTER UPDATE ON logged_days BEGIN
  UPDATE goals SET started_on=(SELECT first_day FROM program_coverage WHERE user_id=NEW.user_id)
    WHERE user_id=NEW.user_id AND started_on IS NULL AND superseded=0 AND deleted_at IS NULL;
END;
