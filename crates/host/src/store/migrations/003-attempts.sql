CREATE TABLE work_jobs (work_id TEXT PRIMARY KEY REFERENCES work(id), operation TEXT NOT NULL CHECK(length(operation) BETWEEN 1 AND 64), title TEXT NOT NULL, language TEXT NOT NULL, lane TEXT NOT NULL CHECK(lane IN ('interactive','background')), failures INTEGER NOT NULL DEFAULT 0 CHECK(failures>=0)) STRICT;
CREATE TABLE work_inputs (work_id TEXT NOT NULL REFERENCES work(id), kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64), reference TEXT NOT NULL, purpose TEXT NOT NULL CHECK(purpose IN ('basis','mention')), PRIMARY KEY(work_id,kind,reference)) STRICT;
CREATE TABLE attempts (id TEXT PRIMARY KEY, work_id TEXT NOT NULL REFERENCES work(id), direction_revision TEXT NOT NULL, instruction_ref TEXT NOT NULL, lane TEXT NOT NULL CHECK(lane IN ('interactive','background')), generation INTEGER NOT NULL CHECK(generation>0), lease_order INTEGER NOT NULL, lease_expires INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('leased','released','accepted','rejected','failed','expired','asked','superseded','stopped')), proposal TEXT, artifact_digest TEXT, artifact_size INTEGER, CHECK((proposal IS NULL)=(artifact_digest IS NULL) AND (proposal IS NULL)=(artifact_size IS NULL))) STRICT;
CREATE UNIQUE INDEX one_open_attempt ON attempts(work_id) WHERE state IN ('leased','released');
CREATE TABLE attempt_inputs (attempt_id TEXT NOT NULL REFERENCES attempts(id), kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64), reference TEXT NOT NULL, purpose TEXT NOT NULL CHECK(purpose IN ('basis','mention')), revision TEXT NOT NULL, PRIMARY KEY(attempt_id,kind,reference)) STRICT;
-- What each input said when the owner was last asked about the wording, and what
-- it said in the last question they answered.
CREATE TABLE wording_inputs (work_id TEXT NOT NULL REFERENCES work(id), kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64), reference TEXT NOT NULL, asked TEXT NOT NULL, answered TEXT, PRIMARY KEY(work_id,kind,reference)) STRICT;
CREATE TABLE source_state (source_id TEXT PRIMARY KEY, digest TEXT) STRICT;
ALTER TABLE work ADD COLUMN reason TEXT CHECK(length(reason) BETWEEN 1 AND 64);
ALTER TABLE results ADD COLUMN attempt_id TEXT REFERENCES attempts(id);
ALTER TABLE current_results ADD COLUMN standing TEXT NOT NULL DEFAULT 'valid' CHECK(standing IN ('valid','redo','review'));
ALTER TABLE clarifications ADD COLUMN detail TEXT;
ALTER TABLE work ADD COLUMN controls INTEGER NOT NULL DEFAULT 0 CHECK(controls>=0);
-- How often Sandy asked about the wording. It moves the revision a control is
-- checked against, so a Resume sent before the question was shown is refused.
ALTER TABLE work ADD COLUMN asks INTEGER NOT NULL DEFAULT 0 CHECK(asks>=0);
ALTER TABLE work ADD COLUMN token TEXT GENERATED ALWAYS AS (CASE controls WHEN 0 THEN revision ELSE revision || '+' || controls END || CASE asks WHEN 0 THEN '' ELSE '?' || asks END) VIRTUAL;
-- A retry or redo that Sandy starts is not a new target, so follow-ups keep
-- waiting. A new direction still holds them through the revision.
DROP TRIGGER hold_queued_on_work_change;
CREATE TRIGGER hold_queued_on_work_change AFTER UPDATE OF state,revision ON work WHEN NEW.revision != OLD.revision OR NEW.state IN ('stopped','waiting','needs_permission') BEGIN
    UPDATE queued_messages SET state='held' WHERE work_id=NEW.id AND state='waiting';
END;
-- A change that arrives while the answer is on its way is not covered by it.
CREATE TRIGGER remember_asked_wording AFTER UPDATE OF reason ON work WHEN NEW.reason='wording_check' BEGIN
    UPDATE work SET asks=asks+1 WHERE id=NEW.id;
    INSERT INTO wording_inputs(work_id,kind,reference,asked)
        SELECT i.work_id,i.kind,i.reference,COALESCE(w.revision,d.current_revision) FROM work_inputs i
        LEFT JOIN work w ON i.kind='direction' AND w.id=i.reference
        LEFT JOIN decisions d ON i.kind='decision' AND d.id=i.reference
        WHERE i.work_id=NEW.id AND COALESCE(w.revision,d.current_revision) IS NOT NULL
        ON CONFLICT(work_id,kind,reference) DO UPDATE SET asked=excluded.asked;
END;
