//! How the person wants a kind of work done, once they said so.
use super::*;

/// All of them go to the brain with every request.
const AT_MOST: i64 = 10;

#[derive(Clone, Debug)]
pub struct Way {
    pub id: String,
    pub channel: String,
    pub message_id: String,
    pub name: String,
    pub cases: String,
    pub how: String,
    pub kept: bool,
}

fn fits(text: &str, most: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= most
        && !text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
}

/// The ways of `which`, oldest first.
fn read(db: &Connection, which: &str, value: &str) -> Result<Vec<Way>, RefusalCode> {
    let mut statement = err(db.prepare(&format!(
        "SELECT id,channel_id,message_id,name,cases,how,kept FROM ways WHERE {which} ORDER BY rowid"
    )))?;
    let rows = err(statement.query_map([value], |r| {
        Ok(Way {
            id: r.get(0)?,
            channel: r.get(1)?,
            message_id: r.get(2)?,
            name: r.get(3)?,
            cases: r.get(4)?,
            how: r.get(5)?,
            kept: r.get(6)?,
        })
    }))?;
    err(rows.collect())
}

impl Store {
    /// Keeps what Sandy proposes in a job. The same twice is one proposal, and a
    /// job has one of a name: the last.
    pub fn propose_way(
        &self,
        work: &str,
        (name, cases, how): (&str, &str, &str),
    ) -> Result<String, RefusalCode> {
        let (name, cases, how) = (name.trim(), cases.trim(), how.trim());
        if !fits(name, 60) || !fits(cases, 200) || !fits(how, 800) {
            return Err(RefusalCode::InvalidRequest);
        }
        let digest = migrate::digest(&format!("{work}\n{name}\n{cases}\n{how}"));
        let id = format!("way_{digest}");
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        err(tx.execute("DELETE FROM ways WHERE kept=0 AND id<>?2 AND lower(name)=lower(?3) AND message_id=(SELECT message_id FROM work WHERE id=?1)", [work, &id, name]))?;
        err(tx.execute("INSERT INTO ways(id,channel_id,message_id,name,cases,how) SELECT ?2,m.channel_id,m.id,?3,?4,?5 FROM work w JOIN messages m ON m.id=w.message_id WHERE w.id=?1 ON CONFLICT(id) DO NOTHING", [work, &id, name, cases, how]))?;
        err(tx.commit())?;
        Ok(id)
    }
    /// The person wants it so, with their own words for `how` when they changed
    /// it. A kept one of the same name goes.
    pub fn keep_way(&self, id: &str, how: Option<&str>) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let way = read(&tx, "id=?1", id)?
            .pop()
            .ok_or(RefusalCode::Unavailable)?;
        let how = how.unwrap_or(&way.how).trim();
        if !fits(how, 800) {
            return Err(RefusalCode::InvalidRequest);
        }
        err(tx.execute(
            "DELETE FROM ways WHERE kept=1 AND id<>?1 AND channel_id=?2 AND lower(name)=lower(?3)",
            [id, &way.channel, &way.name],
        ))?;
        let others = "SELECT COUNT(*) FROM ways WHERE kept=1 AND id<>?1 AND channel_id=?2";
        let others: i64 = err(tx.query_row(others, [id, &way.channel], |r| r.get(0)))?;
        if others >= AT_MOST {
            return Err(RefusalCode::Conflict);
        }
        write(
            &tx,
            "UPDATE ways SET kept=1,how=?2 WHERE id=?1",
            params![id, how],
        )?;
        err(tx.commit())
    }
    pub fn delete_way(&self, id: &str) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(&tx, "DELETE FROM ways WHERE id=?1", [id])?;
        err(tx.commit())
    }
    pub(crate) fn way(&self, id: &str) -> Result<Option<Way>, RefusalCode> {
        Ok(read(&*self.db()?, "id=?1", id)?.pop())
    }
    pub fn ways(&self, channel: &str) -> Result<Vec<Way>, RefusalCode> {
        read(&*self.db()?, "channel_id=?1", channel)
    }
}
