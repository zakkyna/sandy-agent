-- What the person brought from the AI programs on this computer: folders that say
-- how to do one kind of work, each packed whole as it was read. One without a pack
-- was taken away here: its time keeps an older backup from bringing it back.
CREATE TABLE skills (
    name TEXT PRIMARY KEY COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 64),
    about TEXT NOT NULL,
    pack BLOB,
    at INTEGER NOT NULL
) STRICT;
