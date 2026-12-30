-- What an AI program on this computer kept of the person stands beside what they
-- brought from the site of the same maker. SQLite changes no CHECK in place.
CREATE TABLE memory_with_apps (
    source TEXT PRIMARY KEY CHECK (source IN
        ('chatgpt','claude','gemini','other','chatgpt_app','claude_app','gemini_app')),
    text TEXT NOT NULL,
    at INTEGER NOT NULL
) STRICT;
INSERT INTO memory_with_apps(source,text,at) SELECT source,text,at FROM memory;
DROP TABLE memory;
ALTER TABLE memory_with_apps RENAME TO memory;
