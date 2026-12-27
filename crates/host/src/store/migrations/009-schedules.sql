-- A message that the clock sends. An offer counts for nothing until the person
-- turns it on.
CREATE TABLE schedules (
    id TEXT PRIMARY KEY,
    channel_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    -- Who the messages are from.
    actor TEXT NOT NULL,
    text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 2000),
    language TEXT,
    -- As sandy_core::policy::clock reads them: 07:00 and daily.
    at TEXT NOT NULL,
    days TEXT NOT NULL,
    turned_on INTEGER NOT NULL DEFAULT 0 CHECK (turned_on IN (0, 1)),
    -- As this computer's clock shows it: 2026-12-28T07:00.
    next TEXT,
    -- The last time when the run before was not finished yet.
    left_out TEXT
) STRICT;
-- The schedule, the planned time and the time it was sent. NULL for a message
-- that the person wrote.
ALTER TABLE messages ADD COLUMN clock TEXT CHECK (clock IS NULL OR json_valid(clock));
