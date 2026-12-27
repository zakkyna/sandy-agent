-- The small inert package and its permission become usable in one commit.
-- There is never an executable path, an installer script or a global PATH.
CREATE TABLE tool_setups (
    id TEXT PRIMARY KEY,
    work_id TEXT NOT NULL UNIQUE REFERENCES work(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL REFERENCES channels(id),
    step INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    tool_id TEXT NOT NULL,
    package TEXT NOT NULL CHECK (json_valid(package)),
    shown TEXT CHECK (shown IS NULL OR json_valid(shown)),
    scope TEXT NOT NULL,
    binding TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('waiting','queued','uncertain','ready','declined','canceled','unavailable','removed')),
    payload BLOB CHECK (length(payload) BETWEEN 1 AND 4194304),
    CHECK ((status='ready')=(payload IS NOT NULL)),
    CHECK ((status IN ('waiting','queued'))=(shown IS NOT NULL))
) STRICT;
CREATE UNIQUE INDEX active_setup ON tool_setups(channel_id,tool_id)
    WHERE status IN ('waiting','queued','uncertain','ready');
