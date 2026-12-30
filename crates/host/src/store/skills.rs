//! The skills and plugins the person brought from the AI programs on this computer.
use super::*;
use crate::plugins::{Held, Link, Plugin};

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

    pub fn keep_plugin(
        &self,
        plugin: &Plugin,
        pack: &[u8],
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        let Plugin {
            name,
            about,
            holds,
            links,
            ..
        } = plugin;
        if !crate::skills::can_be_named(name) || holds.is_empty() && links.is_empty() {
            return Err(RefusalCode::InvalidRequest);
        }
        let holds = serde_json::to_string(holds).map_err(|_| RefusalCode::InvalidRequest)?;
        let links = serde_json::to_string(links).map_err(|_| RefusalCode::InvalidRequest)?;
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let others = "SELECT count(*) FROM plugins WHERE pack IS NOT NULL AND name<>?1";
        if err(tx.query_row(others, [name], |r| r.get::<_, i64>(0)))? >= AT_MOST {
            return Err(RefusalCode::Conflict);
        }
        write(
            &tx,
            "INSERT INTO plugins(name,about,holds,pack,at,connects) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(name) DO UPDATE SET name=excluded.name, about=excluded.about,
               holds=excluded.holds, pack=excluded.pack, connects=excluded.connects, at=max(excluded.at,at+1)
             WHERE pack IS NOT excluded.pack OR about<>excluded.about OR holds<>excluded.holds OR connects<>excluded.connects",
            params![name, about, holds, pack, now.0 as i64, links],
        )?;
        err(tx.commit())
    }

    pub fn remove_plugin(&self, name: &str, now: UnixMillis) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(
            &tx,
            "UPDATE plugins SET about='', holds='[]', connects='[]', pack=NULL, at=max(?2,at+1) WHERE name=?1 AND pack IS NOT NULL",
            params![name, now.0 as i64],
        )?;
        err(tx.commit())
    }

    /// The name of each, what it is for and the skills in it.
    pub fn plugins(&self) -> Result<Vec<(String, String, Vec<Held>)>, RefusalCode> {
        let db = self.db()?;
        let sql = "SELECT name,about,holds FROM plugins WHERE pack IS NOT NULL ORDER BY name";
        let mut all = err(db.prepare(sql))?;
        let all = err(all.query_map([], |r| {
            let holds: String = r.get(2)?;
            // The database may have come from elsewhere.
            let holds = serde_json::from_str(&holds).unwrap_or_default();
            Ok((r.get(0)?, r.get(1)?, holds))
        }))?;
        err(all.collect())
    }

    /// The name and the address of each service the plugins connect to. Of two with
    /// one name it is the first.
    pub fn services(&self) -> Result<Vec<(String, String)>, RefusalCode> {
        let db = self.db()?;
        let sql = "SELECT connects FROM plugins WHERE pack IS NOT NULL ORDER BY name";
        let mut rows = err(db.prepare(sql))?;
        let rows = err(rows.query_map([], |r| r.get::<_, String>(0)))?;
        let mut all: Vec<(String, String)> = Vec::new();
        for links in rows {
            let links: Vec<Link> = serde_json::from_str(&err(links)?).unwrap_or_default();
            for link in links.into_iter().filter(Link::fits) {
                if !all
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case(&link.name))
                {
                    all.push((link.name, link.address));
                }
            }
        }
        all.sort_by_key(|(name, _)| name.to_lowercase());
        Ok(all)
    }

    pub(crate) fn plugin_pack(&self, name: &str) -> Result<Option<Vec<u8>>, RefusalCode> {
        let sql = "SELECT pack FROM plugins WHERE name=?1 AND pack IS NOT NULL";
        let named = crate::skills::can_be_named(name);
        let db = self.db()?;
        let pack = err(db.query_row(sql, [name], |r| r.get(0)).optional())?;
        Ok(pack.filter(|_| named))
    }
}
