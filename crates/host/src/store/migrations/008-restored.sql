-- The newest message that came with a backup. An address that only an older one
-- names is asked about again: whoever made the backup chose it.
ALTER TABLE workspace ADD COLUMN restored INTEGER NOT NULL DEFAULT 0;
