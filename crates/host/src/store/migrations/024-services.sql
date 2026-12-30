-- The connections of a plugin: the name and the address of each service.
ALTER TABLE plugins ADD COLUMN connects TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(connects));
-- What is asked first now also is a sign-in and a change at such a service. SQLite
-- changes no CHECK in place.
CREATE TABLE questions_with_services (
    id TEXT PRIMARY KEY,
    work_id TEXT NOT NULL REFERENCES work(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('search','address','connect','change')),
    -- The words, the tidied address, the address of the service or the call.
    exact TEXT NOT NULL,
    -- What the person was shown.
    shown TEXT NOT NULL CHECK (json_valid(shown)),
    asked INTEGER NOT NULL,
    answer TEXT CHECK (answer IN ('yes','no')),
    answered INTEGER,
    CHECK ((answer IS NULL) = (answered IS NULL)),
    UNIQUE (work_id, kind, exact)
) STRICT;
INSERT INTO questions_with_services(id,work_id,ordinal,kind,exact,shown,asked,answer,answered)
    SELECT id,work_id,ordinal,kind,exact,shown,asked,answer,answered FROM questions;
DROP TABLE questions;
ALTER TABLE questions_with_services RENAME TO questions;
