//! How the person wants a kind of work done, once they said so.
use super::journal::Job;
use super::*;
use sandy_core::policy::address::invisible;

/// All of them go to the brain with every request.
const AT_MOST: usize = 10;

/// A way the person removed, or one that a newer kept way took the place of.
const MARK: &str = "INSERT OR IGNORE INTO deleted_ways(id) VALUES(?1)";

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

impl Way {
    /// The kept way that goes when the person keeps this one.
    pub fn replaces<'a>(&self, all: &'a [Way]) -> Option<&'a Way> {
        let same = |one: &&Way| one.name.to_lowercase() == self.name.to_lowercase();
        let mut kept = all.iter().filter(|one| one.kept && one.id != self.id);
        kept.find(same)
    }
    /// Stands for all that a card of it shows. What the person decides counts only
    /// for what they saw.
    pub fn revision(&self, all: &[Way]) -> String {
        let old = self.replaces(all).map(|old| (&old.id, &old.how));
        let shown = serde_json::json!([self.name, self.cases, self.how, self.kept, old]);
        migrate::digest(&shown.to_string())
    }
}

/// The lines of `text` as the card shows them: without letters that nobody sees,
/// and without empty lines.
fn lines(text: &str) -> Vec<String> {
    let shown = |line: &str| -> String { line.chars().filter(|c| !invisible(*c)).collect() };
    let lines = text.lines().map(|line| shown(&line.replace('\t', " ")));
    let lines = lines.map(|line| line.trim().to_owned());
    lines.filter(|line| !line.is_empty()).collect()
}

/// It has words, and at most `most` characters.
fn fits(text: &str, most: usize) -> bool {
    (1..=most).contains(&text.chars().count())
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
    /// None if the worker has lost the job or the person has already decided on
    /// this proposal. Repeating it must not displace a newer card of the same name.
    pub(crate) fn propose_way(
        &self,
        job: &Job,
        (name, cases, how): (&str, &str, &str),
    ) -> Result<Option<()>, RefusalCode> {
        let (name, cases) = (lines(name).join(" "), lines(cases).join(" "));
        let how = lines(how).join("\n");
        if !fits(&name, 60) || !fits(&cases, 200) || !fits(&how, 800) {
            return Err(RefusalCode::InvalidRequest);
        }
        let id = serde_json::json!([job.id, name, cases, how]).to_string();
        let id = format!("way_{}", migrate::digest(&id));
        self.change(job, |tx| {
            let sql = "SELECT EXISTS(SELECT 1 FROM deleted_ways WHERE id=?1) OR EXISTS(SELECT 1 FROM ways WHERE id=?1 AND kept=1)";
            if err(tx.query_row(sql, [&id], |r| r.get::<_, bool>(0)))? {
                return Ok(None);
            }
            err(tx.execute("DELETE FROM ways WHERE kept=0 AND id<>?2 AND lower(name)=lower(?3) AND message_id=(SELECT message_id FROM work WHERE id=?1)", [&job.id, &id, &name]))?;
            err(tx.execute("INSERT INTO ways(id,channel_id,message_id,name,cases,how) SELECT ?2,m.channel_id,m.id,?3,?4,?5 FROM work w JOIN messages m ON m.id=w.message_id WHERE w.id=?1 ON CONFLICT(id) DO NOTHING", [&job.id, &id, &name, &cases, &how]))?;
            Ok(Some(()))
        })
        .map(Option::flatten)
    }
    /// The person wants it so, with their own words for `how` when they changed
    /// it. A kept one of the same name goes. `seen` is the revision of the card they
    /// pressed on: a press from before a later change does nothing.
    pub fn keep_way(&self, id: &str, how: Option<&str>, seen: &str) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let channel = "channel_id=(SELECT channel_id FROM ways WHERE id=?1)";
        let all = read(&tx, channel, id)?;
        let way = all.iter().find(|way| way.id == id);
        let way = way.ok_or(RefusalCode::Unavailable)?;
        let how = lines(how.unwrap_or(&way.how)).join("\n");
        if !fits(&how, 800) {
            return Err(RefusalCode::InvalidRequest);
        }
        // The same press again.
        if way.kept && way.how == how {
            return Ok(());
        }
        let old = way.replaces(&all);
        let kept = all.iter().filter(|one| one.kept).count();
        if way.revision(&all) != seen || !way.kept && old.is_none() && kept >= AT_MOST {
            return Err(RefusalCode::Conflict);
        }
        if let Some(old) = old {
            write(&tx, "DELETE FROM ways WHERE id=?1", [&old.id])?;
            write(&tx, MARK, [&old.id])?;
        }
        write(
            &tx,
            "UPDATE ways SET kept=1,how=?2 WHERE id=?1",
            params![id, how],
        )?;
        err(tx.commit())
    }
    pub fn delete_way(&self, id: &str, seen: &str) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let channel = "channel_id=(SELECT channel_id FROM ways WHERE id=?1)";
        let all = read(&tx, channel, id)?;
        let way = all
            .iter()
            .find(|way| way.id == id)
            .ok_or(RefusalCode::Unavailable)?;
        if way.revision(&all) != seen {
            return Err(RefusalCode::Conflict);
        }
        write(&tx, "DELETE FROM ways WHERE id=?1", [id])?;
        write(&tx, MARK, [id])?;
        err(tx.commit())
    }
    pub(crate) fn way(&self, id: &str) -> Result<Option<Way>, RefusalCode> {
        Ok(read(&*self.db()?, "id=?1", id)?.pop())
    }
    pub fn ways(&self, channel: &str) -> Result<Vec<Way>, RefusalCode> {
        read(&*self.db()?, "channel_id=?1", channel)
    }
}
