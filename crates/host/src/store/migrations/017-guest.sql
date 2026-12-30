-- A message the person chose to send once to the guest model. Its text stays in
-- the message. Once spent, it never leaves again.
CREATE TABLE guest_sends (
    work_id TEXT PRIMARY KEY REFERENCES work(id) ON DELETE CASCADE,
    offer TEXT NOT NULL,
    digest TEXT NOT NULL,
    spent INTEGER NOT NULL DEFAULT 0 CHECK (spent IN (0,1))
) STRICT;
