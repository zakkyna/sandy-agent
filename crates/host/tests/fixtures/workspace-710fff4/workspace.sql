PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, sha256 TEXT NOT NULL, applied_at INTEGER NOT NULL) STRICT;
INSERT INTO schema_migrations VALUES(1,'001-chat.sql','4bcbe9265055df47a3478895fa4b23fb66723c75c3dfc575a765cb2a14a8a7c4',1798293745514);
INSERT INTO schema_migrations VALUES(2,'002-folders.sql','02bbca539ce9178ab8bfee322985c9ad7c94da4ec61b7c2d8ddca7db66f1c112',1798293745514);
INSERT INTO schema_migrations VALUES(3,'003-changes.sql','06de89574e17a081cb90832dda1dacccbb769108f7fc5eac7788ea370e4d1fd1',1798293745514);
INSERT INTO schema_migrations VALUES(4,'004-unread.sql','d353ac04e5fd22959e351ce940b4862231ea370fd20646f4f6eaf1bd505324b8',1798293745514);
INSERT INTO schema_migrations VALUES(5,'005-internet.sql','cafc50671422ea5bc18ec6c6fb5ff0a9500d21edeb3f15bdb1fc41ed993d4aac',1798293745514);
CREATE TABLE workspace (id TEXT PRIMARY KEY, host_id TEXT NOT NULL, ownership_generation INTEGER NOT NULL CHECK (ownership_generation > 0), authority_generation TEXT NOT NULL, activation TEXT NOT NULL CHECK (activation IN ('active','quarantined'))) STRICT;
INSERT INTO workspace VALUES('ws_414884eacefefdb3721c590754051833','host_8662d94bbdb4bf0012ccfb9a4c5ad28d',1,'1','active');
CREATE TABLE channels (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspace(id), name TEXT NOT NULL) STRICT;
INSERT INTO channels VALUES('general','ws_414884eacefefdb3721c590754051833','General');
CREATE TABLE messages (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    workspace_id TEXT NOT NULL REFERENCES workspace(id),
    channel_id TEXT NOT NULL REFERENCES channels(id),
    actor TEXT NOT NULL,
    client_message_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    parts TEXT NOT NULL CHECK (json_valid(parts)),
    output_language TEXT,
    reply_to TEXT REFERENCES messages(id) ON DELETE SET NULL,
    created INTEGER NOT NULL,
    UNIQUE (workspace_id, actor, client_message_id)
) STRICT;
INSERT INTO messages VALUES(1,'msg_7c3a361b6ff0711bd953b31540665544','ws_414884eacefefdb3721c590754051833','general','owner','c1','7d222e61ed8b4b7624bae4b947f1d54bc3968587f1c55b54b05b5ab6880973e9','[{"kind":"text","text":"Ubah harga beras jadi 78000","marks":[]},{"kind":"attachment","itemId":"harga","name":"harga.csv","version":"1","digest":"sha256:65d15ce52d5d45f4d5099f0c74df830d959a07a2f512e05350009041cc45587d"}]',NULL,NULL,1798293745625);
CREATE TABLE receipts (
    authority_generation TEXT NOT NULL,
    actor TEXT NOT NULL,
    command_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    body TEXT NOT NULL CHECK (json_valid(body) AND instr(body, '"parts"') = 0),
    created INTEGER NOT NULL,
    PRIMARY KEY (authority_generation, actor, command_id)
) STRICT;
INSERT INTO receipts VALUES('1','owner','c1','b0caa17b866030d8e855f23b65b5f07a7f56f7d50fd7478893c6907550b98a00','{"commandId":"c1","change":"chg_8cbbfd9f893f9c59d1057668cad911d0","message":{"messageId":"msg_7c3a361b6ff0711bd953b31540665544","channelId":"general","clientMessageId":"c1"},"work":[{"state":"pending","workId":"wrk_6a7ba667050924b9dcd4a1e6a4819810"}],"interpretation":"pending","draft":{"draftId":"d","revision":"1"}}',1798293745625);
CREATE TABLE inputs (
    actor TEXT NOT NULL,
    item_id TEXT NOT NULL,
    version TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size > 0),
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    created INTEGER NOT NULL,
    PRIMARY KEY (actor, item_id, version)
) STRICT;
INSERT INTO inputs VALUES('owner','harga','1',35,'65d15ce52d5d45f4d5099f0c74df830d959a07a2f512e05350009041cc45587d',1798293745605);
CREATE TABLE work (
    id TEXT PRIMARY KEY,
    message_id TEXT NOT NULL UNIQUE REFERENCES messages(id) ON DELETE CASCADE,
    state TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision > 0),
    trouble TEXT CHECK (trouble IN ('needs_brain','signed_out','limit','minute_limit','busy','no_model','no_credit','blocked','charged','offline','too_long','broken')),
    -- When work in trouble goes on by itself. For a limit, when it ends.
    go_on_at INTEGER,
    CHECK (trouble IS NULL OR state = 'needs_review'),
    CHECK (go_on_at IS NULL OR trouble IS NOT NULL)
) STRICT;
INSERT INTO work VALUES('wrk_6a7ba667050924b9dcd4a1e6a4819810','msg_7c3a361b6ff0711bd953b31540665544','finished',1,NULL,NULL);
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
INSERT INTO steps VALUES('wrk_6a7ba667050924b9dcd4a1e6a4819810',1,'brain','',NULL,0,0,1798293745638);
INSERT INTO steps VALUES('wrk_6a7ba667050924b9dcd4a1e6a4819810',2,'brain','','[{"arguments":"{\"name\": \"out/harga-baru.csv\", \"text\": \"barang,harga (Rp)\\nberas 5 kg,78000\\n\"}","call_id":"c1","name":"write_file","type":"function_call"}]',1,1,1798293745725);
INSERT INTO steps VALUES('wrk_6a7ba667050924b9dcd4a1e6a4819810',3,'brain','Harga beras sudah saya ubah menjadi Rp78000.',NULL,1,1,1798293745794);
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
    refused INTEGER CHECK (refused IN (0,1)), unread TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(unread)), web TEXT CHECK (web IS NULL OR json_valid(web)),
    PRIMARY KEY (work_id, step, ordinal),
    FOREIGN KEY (work_id, step) REFERENCES steps(work_id, seq) ON DELETE CASCADE,
    CHECK ((ended IS NULL) = (outcome IS NULL) AND (ended IS NULL) = (refused IS NULL)),
    CHECK (ended IS NULL OR refused = 1 OR begun IS NOT NULL)
) STRICT;
INSERT INTO calls VALUES('wrk_6a7ba667050924b9dcd4a1e6a4819810',1,0,'call_5a349ab8de2d2c3ca88eaf7b2d7bdf7e','read_file','{"paths":["attached/harga.csv"]}','read','["harga.csv"]',1798293745644,1798293745717,unistr('Files: attached/harga.csv (57 characters).\u000a== attached/harga.csv\u000abarang,harga (Rp)\u000aberas 5 kg,75000\u000a'),0,'[]',NULL);
INSERT INTO calls VALUES('wrk_6a7ba667050924b9dcd4a1e6a4819810',2,0,'c1','write_file','{"name":"out/harga-baru.csv","text":"barang,harga (Rp)\nberas 5 kg,78000\n"}','write','["harga-baru.csv"]',1798293745730,1798293745787,'Saved out/harga-baru.csv.',0,'[]',NULL);
CREATE TABLE pictures (
    work_id TEXT NOT NULL,
    step INTEGER NOT NULL,
    call INTEGER NOT NULL,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    media_type TEXT NOT NULL,
    bytes BLOB NOT NULL, name TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (work_id, step, call, ordinal),
    FOREIGN KEY (work_id, step, call) REFERENCES calls(work_id, step, ordinal) ON DELETE CASCADE
) STRICT;
CREATE TABLE IF NOT EXISTS "files" (
    id TEXT PRIMARY KEY,
    work_id TEXT NOT NULL REFERENCES work(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL REFERENCES channels(id),
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    -- Two names that differ only in case are one file on a Mac.
    folder TEXT NOT NULL COLLATE NOCASE,
    name TEXT NOT NULL COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 255),
    version INTEGER NOT NULL CHECK (version > 0),
    media_type TEXT NOT NULL,
    pages INTEGER CHECK (pages > 0),
    size INTEGER NOT NULL CHECK (size >= 0),
    digest TEXT NOT NULL CHECK (length(digest) = 64), changed TEXT CHECK (changed IS NULL OR json_valid(changed)),
    UNIQUE (work_id, ordinal)
) STRICT;
INSERT INTO files VALUES('file_3b305416957b9410a0121b71b844a061','wrk_6a7ba667050924b9dcd4a1e6a4819810','general',0,'','harga-baru.csv',1,'text/csv',NULL,35,'cb62a181a3834ad15b392f22e6681b0f259b055395f28ad1b3edbc0c2439f1c1',NULL);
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
CREATE TABLE lasting (
    what TEXT PRIMARY KEY CHECK (what = 'search'),
    allowed INTEGER NOT NULL CHECK (allowed IN (0,1)),
    readers TEXT NOT NULL,
    at INTEGER NOT NULL
) STRICT;
CREATE TRIGGER forget_inputs AFTER DELETE ON messages BEGIN
    DELETE FROM inputs WHERE actor = old.actor
        AND EXISTS (SELECT 1 FROM json_each(old.parts) p WHERE json_extract(p.value,'$.itemId') = inputs.item_id AND json_extract(p.value,'$.version') = inputs.version)
        AND NOT EXISTS (SELECT 1 FROM messages m, json_each(m.parts) p WHERE m.actor = inputs.actor AND json_extract(p.value,'$.itemId') = inputs.item_id AND json_extract(p.value,'$.version') = inputs.version);
END;
COMMIT;
