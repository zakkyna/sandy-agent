-- When the job was last taken up to be worked on, so that what is said to last
-- does not count the time it waited.
ALTER TABLE work ADD COLUMN taken INTEGER;
