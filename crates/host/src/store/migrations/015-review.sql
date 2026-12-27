-- A new revision withdraws every outstanding grant, even after an off/on pair.
CREATE TABLE review_setting (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    revision TEXT NOT NULL,
    permitted TEXT
) STRICT;
INSERT INTO review_setting VALUES (1, hex(randomblob(16)), NULL);

-- No copy of the request, the draft or the other service's feedback.
CREATE TABLE reviews (
    work_id TEXT PRIMARY KEY REFERENCES work(id) ON DELETE CASCADE,
    revision TEXT NOT NULL,
    seen TEXT NOT NULL,
    service TEXT NOT NULL CHECK (service IN ('chatgpt','openrouter')),
    requested INTEGER NOT NULL CHECK (requested IN (0,1)),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','skipped','unchanged','revised')),
    used_input INTEGER NOT NULL DEFAULT 0 CHECK (used_input >= 0),
    used_output INTEGER NOT NULL DEFAULT 0 CHECK (used_output >= 0)
) STRICT;
