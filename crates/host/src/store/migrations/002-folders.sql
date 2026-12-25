-- A handed file may lie in a folder, with "/" between levels; '' is none. The
-- same name in another folder is another file, with its own versions. A file
-- handed over again as it was keeps its version, so a version is not unique.
-- SQLite cannot change what is unique in a table, so the table is made anew.
CREATE TABLE files_in_folders (
    id TEXT PRIMARY KEY,
    work_id TEXT NOT NULL REFERENCES work(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL REFERENCES channels(id),
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    -- Two names that differ only in case are one file on a Mac.
    folder TEXT NOT NULL COLLATE NOCASE,
    name TEXT NOT NULL COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 255),
    version INTEGER NOT NULL CHECK (version > 0),
    media_type TEXT NOT NULL,
    pages INTEGER CHECK (pages > 0),
    size INTEGER NOT NULL CHECK (size >= 0),
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    UNIQUE (work_id, ordinal)
) STRICT;
INSERT INTO files_in_folders SELECT id,work_id,channel_id,ordinal,'',name,version,media_type,pages,size,digest FROM files;
DROP TABLE files;
ALTER TABLE files_in_folders RENAME TO files;
