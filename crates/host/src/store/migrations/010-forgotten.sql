-- Requests the person deleted. Ids only, never words: what must not come back with
-- an old backup, nor when it is sent again.
CREATE TABLE forgotten (
    id TEXT PRIMARY KEY,
    client_message_id TEXT NOT NULL,
    at INTEGER NOT NULL
) STRICT;
