-- Plugins of the AI programs on this computer: several skills that share files,
-- packed together. `holds` lists those skills. As with a skill, one without a pack
-- was taken away here.
CREATE TABLE plugins (
    name TEXT PRIMARY KEY COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 64),
    about TEXT NOT NULL,
    holds TEXT NOT NULL CHECK (json_valid(holds)),
    pack BLOB,
    at INTEGER NOT NULL
) STRICT;
