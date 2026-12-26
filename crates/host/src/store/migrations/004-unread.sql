-- Of the files a call was about, those it could not open: names, as the line of
-- what was done says them.
ALTER TABLE calls ADD COLUMN unread TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(unread));
