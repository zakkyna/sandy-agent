//! The skills the person brought from the AI programs on this computer.
use super::*;

/// More would leave too little of each for the brain to choose by.
const AT_MOST: i64 = 100;

impl Store {
    /// Takes the place of what had this name. The same again changes nothing.
    pub fn keep_skill(
        &self,
        name: &str,
        about: &str,
        pack: &[u8],
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        if !crate::skills::can_be_named(name) || about.is_empty() {
            return Err(RefusalCode::InvalidRequest);
        }
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let others = "SELECT count(*) FROM skills WHERE pack IS NOT NULL AND name<>?1";
        if err(tx.query_row(others, [name], |r| r.get::<_, i64>(0)))? >= AT_MOST {
            return Err(RefusalCode::Conflict);
        }
        write(
            &tx,
            "INSERT INTO skills(name,about,pack,at) VALUES(?1,?2,?3,?4)
             ON CONFLICT(name) DO UPDATE SET name=excluded.name, about=excluded.about,
               pack=excluded.pack, at=max(excluded.at,at+1)
             WHERE pack IS NOT excluded.pack OR about<>excluded.about",
            params![name, about, pack, now.0 as i64],
        )?;
        err(tx.commit())
    }

    pub fn remove_skill(&self, name: &str, now: UnixMillis) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(
            &tx,
            "UPDATE skills SET about='', pack=NULL, at=max(?2,at+1) WHERE name=?1 AND pack IS NOT NULL",
            params![name, now.0 as i64],
        )?;
        err(tx.commit())
    }

    /// The name of each and what it is for.
    pub fn skills(&self) -> Result<Vec<(String, String)>, RefusalCode> {
        let db = self.db()?;
        let sql = "SELECT name,about FROM skills WHERE pack IS NOT NULL ORDER BY name";
        let mut all = err(db.prepare(sql))?;
        let all = err(all.query_map([], |r| Ok((r.get(0)?, r.get(1)?))))?;
        err(all.collect())
    }

    pub(crate) fn skill_pack(&self, name: &str) -> Result<Option<(String, Vec<u8>)>, RefusalCode> {
        let sql = "SELECT name,pack FROM skills WHERE name=?1 AND pack IS NOT NULL";
        let db = self.db()?;
        err(db
            .query_row(sql, [name], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional())
        // The database may have come from elsewhere.
        .map(|one: Option<(String, _)>| one.filter(|(name, _)| crate::skills::can_be_named(name)))
    }
}
