-- What the person was asked before something went to the internet, and what they
-- said. It hangs on the work and not on a step, because steps are thrown away
-- when a job starts again and an answer is not. A backup keeps no yes.
CREATE TABLE questions (
    id TEXT PRIMARY KEY,
    work_id TEXT NOT NULL REFERENCES work(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('search','address')),
    -- The words, or the tidied address.
    exact TEXT NOT NULL,
    -- What the person was shown.
    shown TEXT NOT NULL CHECK (json_valid(shown)),
    asked INTEGER NOT NULL,
    answer TEXT CHECK (answer IN ('yes','no')),
    answered INTEGER,
    CHECK ((answer IS NULL) = (answered IS NULL)),
    UNIQUE (work_id, kind, exact)
) STRICT;
-- The only yes that lasts: searching, with the companies it was said of. Another
-- list of companies is asked about anew. A backup leaves it out.
CREATE TABLE lasting (
    what TEXT PRIMARY KEY CHECK (what = 'search'),
    allowed INTEGER NOT NULL CHECK (allowed IN (0,1)),
    readers TEXT NOT NULL,
    at INTEGER NOT NULL
) STRICT;
-- What a call did on the internet; NULL when nothing left this computer.
ALTER TABLE calls ADD COLUMN web TEXT CHECK (web IS NULL OR json_valid(web));
