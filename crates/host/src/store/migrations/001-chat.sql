-- Every word of the person, of the brain and of a tool hangs on its message:
-- deleting a row of messages deletes them all. What has to outlive a forgotten
-- message, the receipts, holds ids only.
CREATE TABLE workspace (id TEXT PRIMARY KEY, host_id TEXT NOT NULL, ownership_generation INTEGER NOT NULL CHECK (ownership_generation > 0), authority_generation TEXT NOT NULL, activation TEXT NOT NULL CHECK (activation IN ('active','quarantined'))) STRICT;
CREATE TABLE channels (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspace(id), name TEXT NOT NULL) STRICT;
CREATE TABLE messages (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    workspace_id TEXT NOT NULL REFERENCES workspace(id),
    channel_id TEXT NOT NULL REFERENCES channels(id),
    actor TEXT NOT NULL,
    client_message_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    -- As they stand now. A message that waits can still be edited.
    parts TEXT NOT NULL CHECK (json_valid(parts)),
    output_language TEXT,
    reply_to TEXT REFERENCES messages(id) ON DELETE SET NULL,
    created INTEGER NOT NULL,
    UNIQUE (workspace_id, actor, client_message_id)
) STRICT;
-- The answer to a repeated command.
CREATE TABLE receipts (
    authority_generation TEXT NOT NULL,
    actor TEXT NOT NULL,
    command_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    body TEXT NOT NULL CHECK (json_valid(body) AND instr(body, '"parts"') = 0),
    created INTEGER NOT NULL,
    PRIMARY KEY (authority_generation, actor, command_id)
) STRICT;
-- A file that arrived. Its name stands only in the parts of the message.
CREATE TABLE inputs (
    actor TEXT NOT NULL,
    item_id TEXT NOT NULL,
    version TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size > 0),
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    created INTEGER NOT NULL,
    PRIMARY KEY (actor, item_id, version)
) STRICT;
-- One message is one job. revision moves with every pause, resume and stop, and
-- whoever works on the job may only write while it is running at the revision
-- they took it at.
CREATE TABLE work (
    id TEXT PRIMARY KEY,
    message_id TEXT NOT NULL UNIQUE REFERENCES messages(id) ON DELETE CASCADE,
    state TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision > 0),
    trouble TEXT CHECK (trouble IN ('needs_brain','signed_out','limit','offline','too_long','broken')),
    -- When work in trouble goes on by itself. For a limit, when it ends.
    go_on_at INTEGER,
    CHECK (trouble IS NULL OR state = 'needs_review'),
    CHECK (go_on_at IS NULL OR trouble IS NOT NULL)
) STRICT;
CREATE TABLE queued_messages (
    id TEXT PRIMARY KEY,
    message_id TEXT NOT NULL UNIQUE REFERENCES messages(id) ON DELETE CASCADE,
    -- The work it follows. NULL once that was forgotten.
    work_id TEXT REFERENCES work(id) ON DELETE SET NULL,
    revision TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('waiting','held','claimed','removed')),
    position INTEGER NOT NULL
) STRICT;
CREATE TRIGGER hold_queued_on_stop AFTER UPDATE OF state ON work WHEN NEW.state = 'stopped' BEGIN
    UPDATE queued_messages SET state = 'held' WHERE work_id = NEW.id AND state = 'waiting';
END;
-- The journal of a job is its steps and their calls. Together with the message
-- it is the whole conversation, so a job can go on from here after a crash.
CREATE TABLE steps (
    work_id TEXT NOT NULL REFERENCES work(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL CHECK (seq > 0),
    speaker TEXT NOT NULL CHECK (speaker IN ('brain','sandy')),
    say TEXT NOT NULL,
    keep TEXT,
    used_input INTEGER NOT NULL DEFAULT 0 CHECK (used_input >= 0),
    used_output INTEGER NOT NULL DEFAULT 0 CHECK (used_output >= 0),
    created INTEGER NOT NULL,
    PRIMARY KEY (work_id, seq)
) STRICT;
-- begun is committed before the tool runs, the outcome after it. A call with
-- only the first was cut off.
CREATE TABLE calls (
    work_id TEXT NOT NULL,
    step INTEGER NOT NULL,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    call_id TEXT NOT NULL,
    tool TEXT NOT NULL,
    arguments TEXT NOT NULL CHECK (json_valid(arguments)),
    -- NULL for a tool nobody knows.
    kind TEXT CHECK (kind IN ('read','write','run','internet','install','money','send')),
    files TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(files)),
    begun INTEGER,
    ended INTEGER,
    outcome TEXT,
    refused INTEGER CHECK (refused IN (0,1)),
    PRIMARY KEY (work_id, step, ordinal),
    FOREIGN KEY (work_id, step) REFERENCES steps(work_id, seq) ON DELETE CASCADE,
    CHECK ((ended IS NULL) = (outcome IS NULL) AND (ended IS NULL) = (refused IS NULL)),
    CHECK (ended IS NULL OR refused = 1 OR begun IS NOT NULL)
) STRICT;
CREATE TABLE pictures (
    work_id TEXT NOT NULL,
    step INTEGER NOT NULL,
    call INTEGER NOT NULL,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    media_type TEXT NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (work_id, step, call, ordinal),
    FOREIGN KEY (work_id, step, call) REFERENCES calls(work_id, step, ordinal) ON DELETE CASCADE
) STRICT;
-- What was handed over. The bytes lie under their digest in files/objects.
CREATE TABLE files (
    id TEXT PRIMARY KEY,
    work_id TEXT NOT NULL REFERENCES work(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL REFERENCES channels(id),
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    -- Two names that differ only in case are one file on a Mac.
    name TEXT NOT NULL COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 255),
    version INTEGER NOT NULL CHECK (version > 0),
    media_type TEXT NOT NULL,
    pages INTEGER CHECK (pages > 0),
    size INTEGER NOT NULL CHECK (size >= 0),
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    UNIQUE (work_id, ordinal),
    UNIQUE (channel_id, name, version)
) STRICT;
