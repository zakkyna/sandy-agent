-- One rehearsal per request. A revision leaves an id for a late screen and
-- keeps no second copy of the text. A restore can lack the original request.
CREATE TABLE simulated_sends (
    id TEXT PRIMARY KEY,
    work_id TEXT REFERENCES work(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL,
    step INTEGER,
    ordinal INTEGER,
    shown TEXT CHECK (shown IS NULL OR json_valid(shown)),
    binding TEXT,
    at INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('waiting','superseded','queued','declined','canceled','uncertain','accepted')),
    CHECK (work_id IS NOT NULL OR status='uncertain'),
    CHECK (status NOT IN ('waiting','queued') OR (shown IS NOT NULL AND binding IS NOT NULL))
) STRICT;
CREATE UNIQUE INDEX one_simulation ON simulated_sends(work_id) WHERE status<>'superseded';
-- A forgotten, unconfirmed action still warrants a warning. Keep only
-- the channel, never the message, question, preview, audience or time.
CREATE TABLE simulation_warnings (channel_id TEXT PRIMARY KEY) STRICT;
-- An independent record survives replacing the chat database. Losing even
-- its last entry holds the simulator.
CREATE TABLE send_checkpoint (
    id INTEGER PRIMARY KEY CHECK (id=1),
    through INTEGER NOT NULL CHECK (through>=0),
    stamp TEXT NOT NULL,
    held INTEGER NOT NULL CHECK (held IN (0,1))
) STRICT;
INSERT INTO send_checkpoint VALUES(1,0,'',0);
