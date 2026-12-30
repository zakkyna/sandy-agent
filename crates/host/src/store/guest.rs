//! A message to the free AI, without an account. The person agrees once at the
//! start. The app then signs each message with its exact text and the offer of
//! this opening of the workspace. It leaves once, and once more for each earlier
//! message whose answer the free AI asked to wait for.
use super::journal::{GOING, Job, SINCE};
use super::*;
use crate::brains::guest::OFFER;

/// What a worker may do with a job it holds.
pub(crate) enum Claim {
    /// Not a guest message.
    Ordinary,
    /// A guest message that may not leave, or a job no longer held.
    Expired,
    /// What leaves. Handed out again only after [`Store::wait_guest`].
    Send(Talk),
}

/// The new text, and the pairs of message and answer that the free AI already
/// had and gave, oldest first. Nothing else of the chat is told to it.
pub(crate) struct Talk {
    pub earlier: Vec<(String, String)>,
    /// The earlier messages to it that have no answer yet, by number and with
    /// their first words.
    pub going: Vec<(i64, String)>,
    pub text: String,
}

/// What the free AI gives back.
#[derive(Debug, PartialEq)]
pub(crate) enum Said {
    Answer(String),
    /// It needs the answer to the message of this number in [`Talk::going`].
    Wait(i64),
}

/// So much of a message without an answer is told, to know it by.
const FIRST_WORDS: usize = 100;

/// So much of the earlier pairs goes along, the newest first and never half of one.
const MOST_EARLIER: usize = 48_000;

/// The offer of this opening of the workspace.
pub(super) fn fresh_offer() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| io::Error::other("no randomness for the guest offer"))?;
    let opening: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{OFFER}:{opening}"))
}

fn text_digest(text: &str) -> String {
    format!("sha256:{}", migrate::digest(text))
}

/// The text of a message that is one text and nothing else.
fn only_text(parts: &str) -> Option<String> {
    let mut parts: Vec<MessagePart> = serde_json::from_str(parts).ok()?;
    match (parts.pop(), parts.is_empty()) {
        (Some(MessagePart::Text { text, .. }), true) => Some(text),
        _ => None,
    }
}

/// Only pairs that went by this same route: its answers prove that it had them.
fn earlier(db: &Connection, job: &Job) -> Result<Vec<(String, String)>, RefusalCode> {
    let mut statement = err(db.prepare("SELECT m.parts,(SELECT s.say FROM steps s WHERE s.work_id=w.id AND s.speaker='brain' ORDER BY s.seq DESC LIMIT 1) FROM messages m JOIN work w ON w.message_id=m.id JOIN guest_sends g ON g.work_id=w.id WHERE m.channel_id=?1 AND m.seq<?2 AND w.state='finished' AND g.spent=1 AND g.offer LIKE ?3||':%' ORDER BY m.seq DESC"))?;
    let mut rows = err(statement.query(params![job.channel, job.seq, OFFER]))?;
    let (mut pairs, mut room) = (Vec::new(), MOST_EARLIER);
    while let Some(row) = err(rows.next())? {
        let parts: String = err(row.get(0))?;
        let said: Option<String> = err(row.get(1))?;
        let (Some(text), Some(said)) = (only_text(&parts), said) else {
            continue;
        };
        let Some(left) = room.checked_sub(text.len() + said.len()) else {
            break;
        };
        room = left;
        pairs.push((text, said));
    }
    pairs.reverse();
    Ok(pairs)
}

/// Only messages of the same consent: their texts go to the same services.
fn going(db: &Connection, job: &Job, offer: &str) -> Result<Vec<(i64, String)>, RefusalCode> {
    let mut statement = err(db.prepare(&format!("SELECT m.seq,m.parts FROM messages m JOIN work w ON w.message_id=m.id JOIN guest_sends g ON g.work_id=w.id WHERE m.channel_id=?1 AND m.seq<?2 AND g.offer=?3 AND {GOING} ORDER BY m.seq")))?;
    let rows = err(
        statement.query_map(params![job.channel, job.seq, offer], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?))
        }),
    )?;
    let mut going = Vec::new();
    for row in rows {
        let (seq, parts) = err(row)?;
        if let Some(text) = only_text(&parts) {
            going.push((seq, text.chars().take(FIRST_WORDS).collect()));
        }
    }
    Ok(going)
}

/// Whether a job is a guest message, spent or not.
pub(super) fn is_guest(db: &Connection, work_id: &str) -> Result<bool, RefusalCode> {
    err(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM guest_sends WHERE work_id=?1)",
        [work_id],
        |r| r.get(0),
    ))
}

impl Store {
    /// Keeps the consent of a new message, in the write that keeps the message.
    pub(super) fn reserve_guest(
        &self,
        tx: &Transaction<'_>,
        work_id: &str,
        session: &Session,
        request: &SubmitMessage,
    ) -> Result<(), RefusalCode> {
        if session.actor != "owner" || session.device != "local" || request.channel_id != "general"
        {
            return Err(RefusalCode::Unavailable);
        }
        let (Some(grant), Some(text)) = (&request.guest, request.guest_text()) else {
            return Err(RefusalCode::InvalidRequest);
        };
        if grant.offer != self.guest_offer {
            return Err(RefusalCode::Expired);
        }
        if grant.digest != text_digest(text) {
            return Err(RefusalCode::InvalidRequest);
        }
        write(
            tx,
            "INSERT INTO guest_sends(work_id,offer,digest) VALUES(?1,?2,?3)",
            params![work_id, grant.offer, grant.digest],
        )
    }

    /// Takes the one permission to send a guest message. It is spent on the disk
    /// before the caller has the text, so a crash can lose the message but never
    /// send it twice.
    pub(crate) fn claim_guest(&self, job: &Job) -> Result<Claim, RefusalCode> {
        let claim = self.change(job, |tx| {
            let row: Option<(String, String, bool, String)> = err(tx
                .query_row(
                    "SELECT g.offer,g.digest,g.spent,m.parts FROM guest_sends g JOIN work w ON w.id=g.work_id JOIN messages m ON m.id=w.message_id WHERE g.work_id=?1",
                    [&job.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional())?;
            let Some((offer, digest, spent, parts)) = row else {
                return Ok(Claim::Ordinary);
            };
            let Some(text) = only_text(&parts) else {
                return Ok(Claim::Expired);
            };
            // A later revision was stopped, resumed or restored in between.
            if spent
                || job.revision != 1
                || offer != self.guest_offer
                || digest != text_digest(&text)
            {
                return Ok(Claim::Expired);
            }
            write(
                tx,
                "UPDATE guest_sends SET spent=1 WHERE work_id=?1 AND spent=0",
                [&job.id],
            )?;
            Ok(Claim::Send(Talk {
                earlier: earlier(tx, job)?,
                going: going(tx, job, &self.guest_offer)?,
                text,
            }))
        })?;
        Ok(claim.unwrap_or(Claim::Expired))
    }

    /// Lets a guest message wait for the earlier one of the message `seq`, and
    /// then leave again with that answer. Its reply is here, so nothing is on its
    /// way. The one it waits for has ended by then, so this never goes round.
    pub(crate) fn wait_guest(&self, job: &Job, seq: i64) -> Result<Option<()>, RefusalCode> {
        self.change(job, |tx| {
            write(
                tx,
                "UPDATE work SET state='pending',waits_for=(SELECT w.id FROM work w JOIN messages m ON m.id=w.message_id JOIN guest_sends g ON g.work_id=w.id WHERE m.channel_id=?2 AND m.seq=?3) WHERE id=?1 AND ?3<?4",
                params![job.id, job.channel, seq, job.seq],
            )?;
            write(
                tx,
                "UPDATE guest_sends SET spent=0 WHERE work_id=?1 AND spent=1",
                [&job.id],
            )
        })
    }

    /// Keeps the answer and finishes the job in one write. None when the job is
    /// no longer held.
    pub(crate) fn finish_guest(
        &self,
        job: &Job,
        text: &str,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let finished = self.change(job, |tx| {
            write(
                tx,
                &format!("INSERT INTO steps(work_id,seq,speaker,say,created,thought) SELECT ?1,COALESCE(MAX(seq),0)+1,'brain',?2,?3,MAX(0,?3-({SINCE})) FROM steps WHERE work_id=?1"),
                params![job.id, text, now.0 as i64],
            )?;
            // Only a message that was sent can have an answer.
            write(
                tx,
                "UPDATE work SET state='finished' WHERE id=?1 AND EXISTS(SELECT 1 FROM guest_sends WHERE work_id=?1 AND spent=1)",
                [&job.id],
            )?;
            self.hook("before_finish_commit");
            Ok(())
        })?;
        self.hook("after_finish");
        Ok(finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Misuse. A consent from an earlier opening must not fit a later one.
    #[test]
    fn every_opening_has_its_own_offer() {
        let first = fresh_offer().unwrap();
        let second = fresh_offer().unwrap();
        assert_ne!(first, second);
        let opening = first
            .strip_prefix(OFFER)
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap();
        assert_eq!(opening.len(), 32);
        assert!(
            opening
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        );
    }

    // Owner. The consent covers the exact visible text and nothing else.
    #[test]
    fn the_digest_is_of_the_exact_text() {
        assert_eq!(
            text_digest("abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_ne!(text_digest("abc"), text_digest("abc "));
    }
}
