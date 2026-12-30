-- The person asked for research with this message.
ALTER TABLE messages ADD COLUMN research INTEGER CHECK (research IN (0,1));
