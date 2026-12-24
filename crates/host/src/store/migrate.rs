use rusqlite::{Connection, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::io;

const MIGRATION: &str = include_str!("migrations/001-work.sql");

pub fn migrate(
    db: &mut Connection,
    now: u64,
    new_ids: io::Result<(String, String)>,
) -> io::Result<()> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(io::Error::other)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, sha256 TEXT NOT NULL, applied_at INTEGER NOT NULL) STRICT;").map_err(io::Error::other)?;
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 1)",
            [],
            |r| r.get(0),
        )
        .map_err(io::Error::other)?;
    if !exists {
        let (workspace_id, host_id) = new_ids?;
        tx.execute_batch(MIGRATION).map_err(io::Error::other)?;
        let digest = Sha256::digest(MIGRATION.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        tx.execute("INSERT INTO schema_migrations(version,name,sha256,applied_at) VALUES (1,'001-work.sql',?1,?2)", params![digest, now as i64]).map_err(io::Error::other)?;
        tx.execute("INSERT INTO workspace(id,host_id,ownership_generation,authority_generation,activation) VALUES (?1,?2,1,'1','active')", params![workspace_id, host_id]).map_err(io::Error::other)?;
        tx.execute("INSERT INTO channels(id,workspace_id,name) SELECT 'general',id,'General' FROM workspace WHERE id=?1 AND ownership_generation=1", [&workspace_id]).map_err(io::Error::other)?;
    }
    tx.commit().map_err(io::Error::other)
}
