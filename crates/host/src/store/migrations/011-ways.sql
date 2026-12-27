-- How the person wants a kind of work done. A proposal counts for nothing until
-- the person keeps it. It goes with the request it came from.
CREATE TABLE ways (
    id TEXT PRIMARY KEY,
    channel_id TEXT NOT NULL,
    message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    -- The requests it is for.
    cases TEXT NOT NULL CHECK (length(cases) BETWEEN 1 AND 200),
    how TEXT NOT NULL CHECK (length(how) BETWEEN 1 AND 800),
    kept INTEGER NOT NULL DEFAULT 0 CHECK (kept IN (0, 1))
) STRICT;
