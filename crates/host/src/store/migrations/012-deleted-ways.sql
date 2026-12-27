-- Ways the person deleted or replaced by keeping a newer one. Ids only, never words:
-- what must not come back with an old backup, nor when the same job proposes it
-- again.
CREATE TABLE deleted_ways (
    id TEXT PRIMARY KEY
) STRICT;
