-- The earlier job of the chat whose result a job waits for. It goes on once that
-- one has ended.
ALTER TABLE work ADD COLUMN waits_for TEXT REFERENCES work(id) ON DELETE SET NULL;
