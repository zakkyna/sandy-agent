-- What the chat box sends and shows.
-- How the person wants the request done. Missing means careful.
ALTER TABLE messages ADD COLUMN pace TEXT CHECK (pace IN ('quick','careful'));
-- The words the person could read of an answer when they stopped it. They are
-- no answer, and the brain is never told them.
ALTER TABLE work ADD COLUMN stopped_writing TEXT;
-- When the job was first taken up.
ALTER TABLE work ADD COLUMN began INTEGER;
-- How long the brain thought before this step, in milliseconds.
ALTER TABLE steps ADD COLUMN thought INTEGER;
