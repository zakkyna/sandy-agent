CREATE TABLE inputs (actor TEXT NOT NULL, item_id TEXT NOT NULL, version TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL CHECK(size>0), digest TEXT NOT NULL CHECK(length(digest)=64), created INTEGER NOT NULL, PRIMARY KEY(actor,item_id,version)) STRICT;
CREATE TABLE replies (message_id TEXT PRIMARY KEY REFERENCES messages(id), body TEXT NOT NULL, created INTEGER NOT NULL) STRICT;
ALTER TABLE results ADD COLUMN facts TEXT;
