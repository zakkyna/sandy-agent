-- What Sandy noted by itself from a request. It goes with that request. An empty
-- one was forgotten here: its time keeps an older backup, and the same job run
-- again, from bringing it back.
CREATE TABLE remembered (
    id TEXT PRIMARY KEY,
    message_id TEXT REFERENCES messages(id) ON DELETE CASCADE,
    text TEXT NOT NULL CHECK (length(text) <= 300),
    at INTEGER NOT NULL
) STRICT;
