use rusqlite::{Connection, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::io;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "001-work.sql", include_str!("migrations/001-work.sql")),
    (
        2,
        "002-decisions.sql",
        include_str!("migrations/002-decisions.sql"),
    ),
    (
        3,
        "003-attempts.sql",
        include_str!("migrations/003-attempts.sql"),
    ),
    (
        4,
        "004-inputs.sql",
        include_str!("migrations/004-inputs.sql"),
    ),
];

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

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
            return Err(io::Error::other("incompatible workspace schema"));
        }
    }
    Ok(())
}

pub fn migrate(
    db: &mut Connection,
    now: u64,
    new_ids: io::Result<(String, String)>,
    hook: &dyn Fn(&str),
) -> io::Result<()> {
    let mut new_ids = Some(new_ids);
    for (version, name, sql) in MIGRATIONS {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(io::Error::other)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, sha256 TEXT NOT NULL, applied_at INTEGER NOT NULL) STRICT;").map_err(io::Error::other)?;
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
            if *version == 1 {
                let (workspace_id, host_id) = new_ids
                    .take()
                    .ok_or_else(|| io::Error::other("missing workspace ids"))??;
                tx.execute("INSERT INTO workspace(id,host_id,ownership_generation,authority_generation,activation) VALUES (?1,?2,1,'1','active')", params![workspace_id, host_id]).map_err(io::Error::other)?;
                tx.execute("INSERT INTO channels(id,workspace_id,name) SELECT 'general',id,'General' FROM workspace WHERE id=?1 AND ownership_generation=1", [&workspace_id]).map_err(io::Error::other)?;
            }
            if *version == 2 {
                hook("before_decisions_migration_commit");
            }
            if *version == 3 {
                hook("before_attempts_migration_commit");
            }
            if *version == 4 {
                hook("before_inputs_migration_commit");
            }
        }
        tx.commit().map_err(io::Error::other)?;
    }
    Ok(())
}
