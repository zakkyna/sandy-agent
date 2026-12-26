-- The name a picture has for the brain: its path in the job folder, with the
-- page when it shows one.
ALTER TABLE pictures ADD COLUMN name TEXT NOT NULL DEFAULT '';
-- What changed against the file a handed file was made from, as the card says
-- it; NULL when nothing was compared or nothing differs.
ALTER TABLE files ADD COLUMN changed TEXT CHECK (changed IS NULL OR json_valid(changed));
