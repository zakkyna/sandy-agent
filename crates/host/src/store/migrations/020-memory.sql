-- What the person brought from another assistant, one text for each. An empty one
-- was forgotten here: its time keeps an older backup from bringing it back.
CREATE TABLE memory (
    source TEXT PRIMARY KEY CHECK (source IN ('chatgpt','claude','gemini','other')),
    text TEXT NOT NULL,
    at INTEGER NOT NULL
) STRICT;
