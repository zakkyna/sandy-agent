use rusqlite::{Connection, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::io;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "001-chat.sql", include_str!("migrations/001-chat.sql")),
    (
        2,
        "002-folders.sql",
        include_str!("migrations/002-folders.sql"),
    ),
    (
        3,
        "003-changes.sql",
        include_str!("migrations/003-changes.sql"),
    ),
    (
        4,
        "004-unread.sql",
        include_str!("migrations/004-unread.sql"),
    ),
    (
        5,
        "005-internet.sql",
        include_str!("migrations/005-internet.sql"),
    ),
    (6, "006-since.sql", include_str!("migrations/006-since.sql")),
    (
        7,
        "007-chat-box.sql",
        include_str!("migrations/007-chat-box.sql"),
    ),
    (
        8,
        "008-restored.sql",
        include_str!("migrations/008-restored.sql"),
    ),
    (
        9,
        "009-schedules.sql",
        include_str!("migrations/009-schedules.sql"),
    ),
    (
        10,
        "010-forgotten.sql",
        include_str!("migrations/010-forgotten.sql"),
    ),
    (11, "011-ways.sql", include_str!("migrations/011-ways.sql")),
    (
        12,
        "012-deleted-ways.sql",
        include_str!("migrations/012-deleted-ways.sql"),
    ),
    (
        13,
        "013-billing.sql",
        include_str!("migrations/013-billing.sql"),
    ),
    (
        14,
        "014-simulated-send.sql",
        include_str!("migrations/014-simulated-send.sql"),
    ),
    (
        15,
        "015-review.sql",
        include_str!("migrations/015-review.sql"),
    ),
    (
        16,
        "016-private-tools.sql",
        include_str!("migrations/016-private-tools.sql"),
    ),
    (
        17,
        "017-guest.sql",
        include_str!("migrations/017-guest.sql"),
    ),
    (
        18,
        "018-waits-for.sql",
        include_str!("migrations/018-waits-for.sql"),
    ),
    (
        19,
        "019-research.sql",
        include_str!("migrations/019-research.sql"),
    ),
    (
        20,
        "020-memory.sql",
        include_str!("migrations/020-memory.sql"),
    ),
    (
        21,
        "021-remembered.sql",
        include_str!("migrations/021-remembered.sql"),
    ),
    (
        22,
        "022-skills.sql",
        include_str!("migrations/022-skills.sql"),
    ),
    (
        23,
        "023-plugins.sql",
        include_str!("migrations/023-plugins.sql"),
    ),
    (
        24,
        "024-services.sql",
        include_str!("migrations/024-services.sql"),
    ),
    (
        25,
        "025-memory-here.sql",
        include_str!("migrations/025-memory-here.sql"),
    ),
];

pub(super) fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The database was written by a newer Sandy. It is not damaged.
#[derive(Debug)]
pub struct Newer;
impl std::fmt::Display for Newer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("workspace of a newer Sandy")
    }
}
impl std::error::Error for Newer {}

const TABLE: &str = "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, sha256 TEXT NOT NULL, applied_at INTEGER NOT NULL) STRICT;";

pub fn validate(db: &Connection) -> io::Result<()> {
    let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='schema_migrations')", [], |r| r.get(0)).map_err(io::Error::other)?;
    if !exists {
        return Ok(());
    }
    let mut statement = db
        .prepare("SELECT version,name,sha256 FROM schema_migrations ORDER BY version")
        .map_err(io::Error::other)?;
    let mut rows = statement.query([]).map_err(io::Error::other)?;
    while let Some(row) = rows.next().map_err(io::Error::other)? {
        let version: i64 = row.get(0).map_err(io::Error::other)?;
        let name: String = row.get(1).map_err(io::Error::other)?;
        let applied: String = row.get(2).map_err(io::Error::other)?;
        if !MIGRATIONS
            .iter()
            .any(|(v, n, sql)| *v == version && *n == name && digest(sql) == applied)
        {
            // A newer program only ever adds later steps.
            if MIGRATIONS.iter().all(|(v, ..)| *v < version) {
                return Err(io::Error::other(Newer));
            }
            return Err(io::Error::other("incompatible workspace schema"));
        }
    }
    Ok(())
}

/// As [`validate`], and nothing was added to it, left out or changed: it is what
/// the same migrations make in a new database.
pub fn validate_whole(db: &Connection) -> io::Result<()> {
    validate(db)?;
    let made = |db: &Connection| -> rusqlite::Result<Vec<(String, Option<String>)>> {
        db.prepare("SELECT name,sql FROM sqlite_schema ORDER BY name")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    };
    let last: i64 = db
        .query_row("SELECT max(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .map_err(io::Error::other)?;
    let new = Connection::open_in_memory().map_err(io::Error::other)?;
    new.execute_batch(TABLE).map_err(io::Error::other)?;
    for (version, _, sql) in MIGRATIONS {
        if *version <= last {
            new.execute_batch(sql).map_err(io::Error::other)?;
        }
    }
    if made(db).map_err(io::Error::other)? != made(&new).map_err(io::Error::other)? {
        return Err(io::Error::other("incompatible workspace schema"));
    }
    Ok(())
}

pub fn migrate(
    db: &mut Connection,
    now: u64,
    new_ids: io::Result<(String, String)>,
) -> io::Result<()> {
    let mut new_ids = Some(new_ids);
    for (version, name, sql) in MIGRATIONS {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(io::Error::other)?;
        tx.execute_batch(TABLE).map_err(io::Error::other)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version=?1)",
                [version],
                |r| r.get(0),
            )
            .map_err(io::Error::other)?;
        if !exists {
            tx.execute_batch(sql).map_err(io::Error::other)?;
            tx.execute(
                "INSERT INTO schema_migrations(version,name,sha256,applied_at) VALUES(?1,?2,?3,?4)",
                params![version, name, digest(sql), now as i64],
            )
            .map_err(io::Error::other)?;
        }
        // The first schema is the one a new workspace starts with.
        if !exists && *version == 1 {
            let (workspace_id, host_id) = new_ids
                .take()
                .ok_or_else(|| io::Error::other("missing workspace ids"))??;
            tx.execute("INSERT INTO workspace(id,host_id,ownership_generation,authority_generation,activation) VALUES (?1,?2,1,'1','active')", params![workspace_id, host_id]).map_err(io::Error::other)?;
            tx.execute("INSERT INTO channels(id,workspace_id,name) SELECT 'general',id,'General' FROM workspace WHERE id=?1", [&workspace_id]).map_err(io::Error::other)?;
        }
        tx.commit().map_err(io::Error::other)?;
    }
    Ok(())
}
