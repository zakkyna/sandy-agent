-- What the chat box sends and shows.
-- How the person wants the request done. Missing means careful.
ALTER TABLE messages ADD COLUMN pace TEXT CHECK (pace IN ('quick','careful'));
-- When the job was first taken up.
ALTER TABLE work ADD COLUMN began INTEGER;
-- How long the brain thought before this step, in milliseconds.
ALTER TABLE steps ADD COLUMN thought INTEGER;
