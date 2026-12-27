-- Requests the person deleted. Ids only, never words: what must not come back
-- with an old backup.
CREATE TABLE forgotten (id TEXT PRIMARY KEY, at INTEGER NOT NULL) STRICT;
