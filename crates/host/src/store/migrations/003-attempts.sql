CREATE TABLE work_jobs (work_id TEXT PRIMARY KEY REFERENCES work(id), operation TEXT NOT NULL CHECK(length(operation) BETWEEN 1 AND 64), title TEXT NOT NULL, language TEXT NOT NULL, lane TEXT NOT NULL CHECK(lane IN ('interactive','background')), failures INTEGER NOT NULL DEFAULT 0 CHECK(failures>=0)) STRICT;
CREATE TABLE work_inputs (work_id TEXT NOT NULL REFERENCES work(id), kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64), reference TEXT NOT NULL, purpose TEXT NOT NULL CHECK(purpose IN ('basis','mention')), PRIMARY KEY(work_id,kind,reference)) STRICT;
CREATE TABLE attempts (id TEXT PRIMARY KEY, work_id TEXT NOT NULL REFERENCES work(id), direction_revision TEXT NOT NULL, instruction_ref TEXT NOT NULL, lane TEXT NOT NULL CHECK(lane IN ('interactive','background')), generation INTEGER NOT NULL CHECK(generation>0), lease_order INTEGER NOT NULL UNIQUE, lease_expires INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('leased','released','accepted','rejected','failed','expired','asked','superseded','stopped')), proposal TEXT, artifact_digest TEXT, artifact_size INTEGER, CHECK((proposal IS NULL)=(artifact_digest IS NULL) AND (proposal IS NULL)=(artifact_size IS NULL))) STRICT;
CREATE UNIQUE INDEX one_open_attempt ON attempts(work_id) WHERE state IN ('leased','released');
CREATE TABLE attempt_inputs (attempt_id TEXT NOT NULL REFERENCES attempts(id), kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64), reference TEXT NOT NULL, purpose TEXT NOT NULL CHECK(purpose IN ('basis','mention')), revision TEXT NOT NULL, PRIMARY KEY(attempt_id,kind,reference)) STRICT;
-- What the inputs said when the owner last answered a question about the wording.
CREATE TABLE settled_inputs (work_id TEXT NOT NULL REFERENCES work(id), kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64), reference TEXT NOT NULL, revision TEXT NOT NULL, PRIMARY KEY(work_id,kind,reference)) STRICT;
CREATE TABLE source_state (source_id TEXT PRIMARY KEY, digest TEXT) STRICT;
-- A change with rows here is seen only with these channels as well as its own.
CREATE TABLE change_needs (change_id TEXT NOT NULL REFERENCES changes(change_id), channel_id TEXT NOT NULL REFERENCES channels(id), PRIMARY KEY(change_id,channel_id)) STRICT;
ALTER TABLE work ADD COLUMN reason TEXT CHECK(length(reason) BETWEEN 1 AND 64);
ALTER TABLE results ADD COLUMN attempt_id TEXT REFERENCES attempts(id);
ALTER TABLE current_results ADD COLUMN standing TEXT NOT NULL DEFAULT 'valid' CHECK(standing IN ('valid','redo','review'));
ALTER TABLE clarifications ADD COLUMN detail TEXT;
ALTER TABLE work ADD COLUMN controls INTEGER NOT NULL DEFAULT 0 CHECK(controls>=0);
ALTER TABLE work ADD COLUMN token TEXT GENERATED ALWAYS AS (CASE controls WHEN 0 THEN revision ELSE revision || '+' || controls END) VIRTUAL;
-- A retry or redo that Sandy starts is not a new target, so follow-ups keep
-- waiting. A new direction still holds them through the revision.
DROP TRIGGER hold_queued_on_work_change;
CREATE TRIGGER hold_queued_on_work_change AFTER UPDATE OF state,revision ON work WHEN NEW.revision != OLD.revision OR NEW.state IN ('stopped','waiting','needs_permission') BEGIN
    UPDATE queued_messages SET state='held' WHERE work_id=NEW.id AND state='waiting';
END;
