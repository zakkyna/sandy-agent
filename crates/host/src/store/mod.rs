mod chat;
mod control;
mod find;
pub(crate) use find::snippet;
mod forget;
pub(crate) use forget::remove;
pub(crate) mod guest;
mod inputs;
pub(crate) mod journal;
pub(crate) mod migrate;
pub use migrate::Newer;
mod questions;
pub(crate) use questions::Response;
pub(crate) mod review;
mod schedules;
pub(crate) mod sends;
pub(crate) mod setups;
pub use schedules::Schedule;
mod memory;
pub(crate) use memory::AT_MOST;
mod skills;
mod ways;
pub use ways::Way;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sandy_core::ports::{Fingerprint, Session, StoreTx, UnixMillis};
use sandy_core::protocol::{
    MessagePart, MessageRef, Pace, Receipt, ReferenceTarget, RefusalCode, SubmitMessage,
};
use sandy_core::use_cases::{
    get_receipt,
    submit_message::{self, Decision},
};
use sha2::{Digest, Sha256};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// How long a change waits for another program that has the database.
const BUSY: std::time::Duration = std::time::Duration::from_secs(5);

pub struct Store {
    // Only the host may supply a reviewed source. This build has none.
    pub(crate) tool_source: Option<Box<dyn crate::capability::Source>>,
    /// What a guest message must name. It is new each time the workspace opens,
    /// so no consent outlives that. Not a credential.
    pub(crate) guest_offer: String,
    db: Mutex<Connection>,
    ownership_generation: i64,
    workspace_id: String,
    hook: Box<dyn Fn(&str) + Send + Sync>,
    last_read: Mutex<Option<chat::LastRead>>,
    /// Whether deleted words may still stand on the disk.
    untidy: AtomicBool,
}
struct ReadTx<'a>(&'a Connection);

impl StoreTx for ReadTx<'_> {
    type Error = String;
    fn authority(&self) -> Result<String, String> {
        self.0
            .query_row(
                "SELECT authority_generation FROM workspace WHERE activation='active'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())
    }
    fn receipt(
        &self,
        authority: &str,
        actor: &str,
        command_id: &str,
    ) -> Result<Option<(String, Receipt)>, String> {
        let row: Option<(String,String)> = self.0.query_row("SELECT fingerprint,body FROM receipts WHERE authority_generation=?1 AND actor=?2 AND command_id=?3", params![authority,actor,command_id], |r| Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
        row.map(|(fingerprint, body)| {
            serde_json::from_str(&body)
                .map(|receipt| (fingerprint, receipt))
                .map_err(|e| e.to_string())
        })
        .transpose()
    }
    fn message(
        &self,
        actor: &str,
        client_message_id: &str,
    ) -> Result<Option<(String, MessageRef)>, String> {
        self.0.query_row("SELECT fingerprint,id,channel_id,client_message_id FROM messages WHERE actor=?1 AND client_message_id=?2", params![actor,client_message_id], |r| Ok((r.get(0)?,MessageRef { message_id:r.get(1)?, channel_id:r.get(2)?, client_message_id:r.get(3)? }))).optional().map_err(|e|e.to_string())
    }
    fn work_channel(&self, work_id: &str) -> Result<Option<String>, String> {
        self.0
            .query_row(
                "SELECT m.channel_id FROM work w JOIN messages m ON m.id=w.message_id WHERE w.id=?1",
                [work_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())
    }
    fn target_available(&self, channel: &str, reply_to: Option<&str>) -> Result<bool, String> {
        self.0.query_row("SELECT EXISTS(SELECT 1 FROM channels WHERE id=?1) AND (?2 IS NULL OR EXISTS(SELECT 1 FROM messages WHERE id=?2 AND channel_id=?1))",params![channel,reply_to],|r|r.get(0)).map_err(|e|e.to_string())
    }
}

struct Sha256Fingerprint;
impl Fingerprint for Sha256Fingerprint {
    fn fingerprint(&self, value: &serde_json::Value) -> Result<String, RefusalCode> {
        let bytes = serde_json::to_vec(value).map_err(|_| RefusalCode::InvalidRequest)?;
        Ok(Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    }
}

fn message_fingerprint(request: &SubmitMessage) -> Result<String, RefusalCode> {
    let mut body = serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?;
    // A replay after restore is still the same message.
    body["authorityGeneration"] = "1".into();
    body.as_object_mut()
        .ok_or(RefusalCode::InvalidRequest)?
        .remove("commandId");
    Sha256Fingerprint.fingerprint(&body)
}

fn err<T>(r: rusqlite::Result<T>) -> Result<T, RefusalCode> {
    r.map_err(|_| RefusalCode::StorageUnavailable)
}
fn write(
    tx: &Transaction<'_>,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<(), RefusalCode> {
    if err(tx.execute(sql, params))? == 1 {
        Ok(())
    } else {
        Err(RefusalCode::StorageUnavailable)
    }
}

/// The one job of a message. It waits while a file of the message is not here.
fn add_work(tx: &Transaction<'_>, work_id: &str, message_id: &str) -> Result<(), RefusalCode> {
    let state = if inputs::missing(tx, message_id)? {
        "pending_inputs"
    } else {
        "pending"
    };
    write(
        tx,
        "INSERT INTO work(id,message_id,state) VALUES(?1,?2,?3)",
        params![work_id, message_id, state],
    )
}

pub(crate) fn selected_results(parts: &[MessagePart]) -> impl Iterator<Item = (&str, &str)> {
    parts.iter().filter_map(|part| match part {
        MessagePart::Reference {
            target: ReferenceTarget::Result,
            id,
            version,
        } => Some((id.as_str(), version.as_str())),
        _ => None,
    })
}

fn insert_message(
    tx: &Transaction<'_>,
    store: &Store,
    actor: &str,
    request: &SubmitMessage,
    fingerprint: &str,
    ids: (&str, &str),
    now: UnixMillis,
) -> Result<(), RefusalCode> {
    let (message_id, work_id) = ids;
    for (id, version) in selected_results(&request.parts) {
        let present: bool = err(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE id=?1 AND channel_id=?2 AND CAST(version AS TEXT)=?3)",
            params![id, request.channel_id, version],
            |row| row.get(0),
        ))?;
        if !present {
            return Err(RefusalCode::Unavailable);
        }
    }
    let parts = serde_json::to_string(&request.parts).map_err(|_| RefusalCode::InvalidRequest)?;
    write(
        tx,
        "INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,output_language,reply_to,created,pace,research) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![
            message_id,
            store.workspace_id,
            request.channel_id,
            actor,
            request.client_message_id,
            fingerprint,
            parts,
            request.output_language,
            request.reply_to,
            now.0 as i64,
            request.pace.map(Pace::as_str),
            request.research
        ],
    )?;
    store.hook("after_message_before_work");
    add_work(tx, work_id, message_id)
}

/// The job of a message, as a receipt names it.
fn work_of(db: &Connection, message_id: &str) -> Result<Option<serde_json::Value>, RefusalCode> {
    err(db
        .query_row(
            "SELECT id,state FROM work WHERE message_id=?1",
            [message_id],
            |r| {
                Ok(serde_json::json!({"workId":r.get::<_,String>(0)?,"state":r.get::<_,String>(1)?}))
            },
        )
        .optional())
}

fn keep_receipt(
    tx: &Transaction<'_>,
    authority: &str,
    actor: &str,
    fingerprint: &str,
    receipt: &Receipt,
    now: UnixMillis,
) -> Result<(), RefusalCode> {
    let body = serde_json::to_string(receipt).map_err(|_| RefusalCode::StorageUnavailable)?;
    write(
        tx,
        "INSERT INTO receipts(authority_generation,actor,command_id,fingerprint,body,created) VALUES(?1,?2,?3,?4,?5,?6)",
        params![
            authority,
            actor,
            receipt.command_id,
            fingerprint,
            body,
            now.0 as i64
        ],
    )
}

impl Store {
    pub fn set_test_max_page_count(&self, pages: u32) -> io::Result<()> {
        let db = self
            .db
            .lock()
            .map_err(|_| io::Error::other("store lock poisoned"))?;
        db.pragma_update(None, "max_page_count", pages)
            .map_err(io::Error::other)
    }
    pub fn open(
        path: &Path,
        now: UnixMillis,
        new_ids: io::Result<(String, String)>,
        hook: Box<dyn Fn(&str) + Send + Sync>,
    ) -> io::Result<Self> {
        let inspection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(io::Error::other)?;
        migrate::validate(&inspection)?;
        drop(inspection);
        let mut db = Connection::open(path).map_err(io::Error::other)?;
        db.busy_timeout(BUSY).map_err(io::Error::other)?;
        db.execute_batch(
            // What is deleted is overwritten, not only forgotten.
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;",
        )
        .map_err(io::Error::other)?;
        #[cfg(target_os = "macos")]
        db.execute_batch("PRAGMA fullfsync=ON; PRAGMA checkpoint_fullfsync=ON;")
            .map_err(io::Error::other)?;
        let foreign_keys: i64 = db
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        let journal: String = db
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        let synchronous: i64 = db
            .query_row("PRAGMA synchronous", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        if foreign_keys != 1 || journal != "wal" || synchronous != 2 {
            return Err(io::Error::other(
                "required SQLite durability settings unavailable",
            ));
        }
        migrate::migrate(&mut db, now.0, new_ids)?;
        // No approval may start an installation after a restart.
        db.execute(
            "UPDATE tool_setups SET status='canceled',shown=NULL WHERE status='queued'",
            [],
        )
        .map_err(io::Error::other)?;
        // Whoever worked on a job is gone. It goes on from its journal.
        db.execute(
            "UPDATE work SET state='interrupted' WHERE state='running'",
            [],
        )
        .map_err(io::Error::other)?;
        // Old pages in the log may still hold what was deleted.
        let busy: bool = db
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
            .map_err(io::Error::other)?;
        let (workspace_id, ownership_generation) = db
            .query_row(
                "SELECT id,ownership_generation FROM workspace WHERE activation='active'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(io::Error::other)?;
        Ok(Self {
            db: Mutex::new(db),
            tool_source: None,
            guest_offer: guest::fresh_offer()?,
            ownership_generation,
            workspace_id,
            hook,
            last_read: Mutex::default(),
            untidy: AtomicBool::new(busy),
        })
    }
    fn db(&self) -> Result<MutexGuard<'_, Connection>, RefusalCode> {
        self.db.lock().map_err(|_| RefusalCode::StorageUnavailable)
    }
    /// A change, refused when another program has taken the workspace over.
    fn write_tx<'a>(&self, db: &'a mut Connection) -> Result<Transaction<'a>, RefusalCode> {
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let active: bool = err(tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace WHERE id=?1 AND ownership_generation=?2 AND activation='active')", params![self.workspace_id,self.ownership_generation], |r| r.get(0)))?;
        if active {
            Ok(tx)
        } else {
            Err(RefusalCode::Unavailable)
        }
    }
    pub fn hook(&self, name: &str) {
        (self.hook)(name);
    }
    #[cfg(feature = "phone-loopback")]
    pub(crate) fn workspace_id(&self) -> &str {
        &self.workspace_id
    }
    pub fn channels(&self) -> Result<Vec<String>, RefusalCode> {
        let db = self.db()?;
        let mut statement = err(db.prepare("SELECT id FROM channels"))?;
        err(err(statement.query_map([], |r| r.get(0)))?.collect())
    }
    /// The owner at this computer, with what the workspace allows now.
    pub fn session(&self) -> Result<Session, RefusalCode> {
        let grants = self.channels()?;
        let db = self.db()?;
        let authority_generation = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        Ok(Session {
            grants,
            authority_generation,
            ..Session::owner()
        })
    }
    /// The channels of the owner, when the session is still good.
    pub fn authorize(&self, session: &Session, authority: &str) -> Result<(), RefusalCode> {
        let db = self.db()?;
        let current = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &current)?;
        if authority == current {
            Ok(())
        } else {
            Err(RefusalCode::Expired)
        }
    }
    pub fn receipt(&self, session: &Session, id: &str) -> Result<Receipt, RefusalCode> {
        let db = self.db()?;
        get_receipt::get_receipt(&ReadTx(&db), session, id)
    }
    pub fn submit(
        &self,
        session: &Session,
        request: &SubmitMessage,
        ids: io::Result<(String, String, String)>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        self.submit_with_review(session, request, ids, now, None)
    }
    pub(crate) fn submit_with_review(
        &self,
        session: &Session,
        request: &SubmitMessage,
        ids: io::Result<(String, String, String)>,
        now: UnixMillis,
        review: Option<&review::Access>,
    ) -> Result<Receipt, RefusalCode> {
        let body = serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?;
        let fingerprint = Sha256Fingerprint.fingerprint(&body)?;
        let message_fingerprint = message_fingerprint(request)?;
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let decision = submit_message::submit_message(
            &ReadTx(&tx),
            session,
            request,
            &fingerprint,
            &message_fingerprint,
        )?;
        let existing = match decision {
            Decision::Replay(receipt) => return Ok(*receipt),
            Decision::Accept(existing) => existing,
        };
        let (message_id, change_id, work_id) = ids.map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut work = Vec::new();
        let message = if let Some(message) = existing {
            work.extend(work_of(&tx, &message.message_id)?);
            message
        } else {
            // The person deleted it. The app may not know that it had arrived.
            let gone = "SELECT EXISTS(SELECT 1 FROM forgotten WHERE client_message_id=?1)";
            if err(tx.query_row(gone, [&request.client_message_id], |r| r.get(0)))? {
                return Err(RefusalCode::Conflict);
            }
            insert_message(
                &tx,
                self,
                &session.actor,
                request,
                &message_fingerprint,
                (&message_id, &work_id),
                now,
            )?;
            if request.guest.is_some() {
                self.reserve_guest(&tx, &work_id, session, request)?;
            } else {
                review::reserve(&tx, &work_id, request, review)?;
            }
            work.extend(work_of(&tx, &message_id)?);
            MessageRef {
                message_id,
                channel_id: request.channel_id.clone(),
                client_message_id: request.client_message_id.clone(),
            }
        };
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change_id,
            message: Some(message),
            work,
            interpretation: "pending".into(),
            applied: None,
            held: None,
            draft: Some(request.draft.clone()),
        };
        keep_receipt(
            &tx,
            &request.authority_generation,
            &session.actor,
            &fingerprint,
            &receipt,
            now,
        )?;
        (self.hook)("before_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
        (self.hook)("after_commit_before_reply");
        Ok(receipt)
    }
    pub fn read_message(
        &self,
        session: &Session,
        id: &str,
    ) -> Result<Vec<MessagePart>, RefusalCode> {
        let db = self.db()?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        let (channel, parts): (String, String) = err(db
            .query_row(
                "SELECT channel_id,parts FROM messages WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?
        .ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) {
            return Err(RefusalCode::Unavailable);
        }
        serde_json::from_str(&parts).map_err(|_| RefusalCode::StorageUnavailable)
    }
    /// Removes stored bytes that nothing refers to any more.
    pub fn collect_orphans(
        &self,
        dirs: &[&Path],
        now: UnixMillis,
        grace: std::time::Duration,
    ) -> Result<usize, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut count = 0;
        for dir in dirs {
            for entry in std::fs::read_dir(dir).map_err(|_| RefusalCode::StorageUnavailable)? {
                let entry = entry.map_err(|_| RefusalCode::StorageUnavailable)?;
                let meta = std::fs::symlink_metadata(entry.path())
                    .map_err(|_| RefusalCode::StorageUnavailable)?;
                if !meta.is_file() {
                    continue;
                }
                let modified = meta
                    .modified()
                    .map_err(|_| RefusalCode::StorageUnavailable)?
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|_| RefusalCode::StorageUnavailable)?
                    .as_millis();
                if modified.saturating_add(grace.as_millis()) > now.0 as u128 {
                    continue;
                }
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                let referenced: bool = err(tx.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE digest=?1) OR EXISTS(SELECT 1 FROM inputs WHERE digest=?1)", [name], |r| r.get(0)))?;
                if referenced {
                    continue;
                }
                std::fs::remove_file(entry.path()).map_err(|_| RefusalCode::StorageUnavailable)?;
                count += 1;
            }
        }
        err(tx.commit())?;
        Ok(count)
    }
}

/// The newest migration that [`quiet`] was checked against. Kept ways, skills,
/// plugins with their connections and what Sandy remembers stay as they are: they
/// permit nothing and start nothing. The keys of the services are never in a copy.
pub const QUIET_CHECKED_MIGRATION: i64 = 25;

/// Makes a copy of the workspace safe to open: no permission is left in it and no
/// job goes on by itself. The person sees what they saw before.
pub fn quiet(db: &mut Connection, new_authority: &str) -> rusqlite::Result<()> {
    db.pragma_update(None, "secure_delete", true)?;
    db.pragma_update(None, "foreign_keys", true)?;
    let tx = db.transaction()?;
    // A backup grants nothing. The local dispatch record is checked on open.
    tx.execute(
        "UPDATE simulated_sends SET status='canceled' WHERE status IN ('waiting','queued')",
        [],
    )?;
    // No guest message leaves from a copy, whether or not it had left before.
    tx.execute("UPDATE guest_sends SET spent=1", [])?;
    // A restored snapshot grants no setup, even on the same computer.
    tx.execute(
        "UPDATE tool_setups SET payload=NULL,shown=NULL,
         status=CASE WHEN status='ready' THEN 'unavailable'
                     WHEN status IN ('waiting','queued') THEN 'canceled' ELSE status END",
        [],
    )?;
    let jobs: Vec<String> = {
        let mut statement =
            tx.prepare("SELECT id FROM work WHERE state NOT IN ('finished','stopped')")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for job in jobs {
        questions::keep_sent(&tx, &job)?;
        tx.execute(
            "DELETE FROM steps WHERE work_id=?1 AND NOT (speaker='sandy' AND keep IS ?2)",
            params![job, journal::SENT],
        )?;
    }
    tx.execute_batch("UPDATE schedules SET turned_on=0, next=NULL; DELETE FROM lasting; DELETE FROM questions WHERE answer IS NULL OR answer='yes'; UPDATE work SET state='paused', revision=revision+1, trouble=NULL, billing_unknown=0, go_on_at=NULL, waits_for=NULL WHERE state NOT IN ('finished','stopped');")?;
    tx.execute_batch(
        "UPDATE review_setting SET revision=hex(randomblob(16)), permitted=NULL;
                      UPDATE reviews SET status='skipped' WHERE status='pending';",
    )?;
    tx.execute(
        "UPDATE workspace SET authority_generation=?1, restored=(SELECT COALESCE(MAX(seq),0) FROM messages)",
        [new_authority],
    )?;
    tx.commit()
}
