use inkthread_application::{Commit, Repository, hash, initial};
use inkthread_protocol::{Result, View, error};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value as V, json};
use std::path::Path;

pub struct Store(Connection);
fn io<T>(_: T) -> V {
    error("STORAGE_ERROR")
}
fn encode(v: &impl serde::Serialize) -> Result<String> {
    serde_json::to_string(v).map_err(io)
}
fn open(path: &Path, key: Option<&str>) -> Result<Connection> {
    let db = Connection::open(path).map_err(io)?;
    if let Some(k) = key {
        if k.len() != 64 || !k.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(error("INVALID_KEY"));
        }
        db.execute_batch(&format!("PRAGMA key = \"x'{k}'\";"))
            .map_err(io)?;
        let _: String = db
            .query_row("PRAGMA cipher_version", [], |r| r.get(0))
            .map_err(io)?;
    }
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON; PRAGMA temp_store=MEMORY; PRAGMA trusted_schema=OFF;").map_err(io)?;
    Ok(db)
}
impl Store {
    pub fn new(path: &Path, key: Option<&str>, create: bool) -> Result<Self> {
        if !create && !path.is_file() {
            return Err(error("MISSING_DATABASE"));
        }
        let db = open(path, key)?;
        if create {
            db.execute_batch(
                "BEGIN IMMEDIATE;
 CREATE TABLE state(seq INTEGER PRIMARY KEY, body TEXT NOT NULL);
 CREATE TABLE receipts(op TEXT PRIMARY KEY,digest TEXT,reply TEXT);
 CREATE TABLE history(id TEXT,rev INTEGER,record TEXT,PRIMARY KEY(id,rev));
 CREATE TABLE changes(seq INTEGER PRIMARY KEY,delta TEXT);
 CREATE TABLE audit(seq INTEGER PRIMARY KEY,op TEXT,kind TEXT,source TEXT,at INTEGER,target TEXT);
 CREATE TABLE assets(id TEXT PRIMARY KEY,bytes BLOB NOT NULL);
 CREATE TABLE objects(seq INTEGER PRIMARY KEY,record TEXT);
 PRAGMA user_version=1;",
            )
            .map_err(io)?;
            let v = initial();
            db.execute("INSERT INTO state VALUES (0,?)", [encode(&v)?])
                .map_err(io)?;
            for card in v.cards.values() {
                db.execute(
                    "INSERT INTO history VALUES (?,0,?)",
                    params![
                        card.id,
                        encode(&json!({"card":card,"source":"init","time":0}))?
                    ],
                )
                .map_err(io)?;
            }
            db.execute_batch("COMMIT").map_err(io)?;
        }
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(io)?;
        if version != 1 {
            return Err(error("FORMAT_VERSION"));
        }
        Ok(Self(db))
    }
    pub fn snapshot(&self, file: &Path, key: Option<&str>) -> Result<()> {
        let mut out = open(file, key)?;
        {
            let b = rusqlite::backup::Backup::new(&self.0, &mut out).map_err(io)?;
            b.run_to_completion(128, std::time::Duration::from_millis(5), None)
                .map_err(io)?;
        }
        let copy = Self(out);
        copy.verify()?;
        if copy.load()? != self.load()? {
            return Err(error("BACKUP_MISMATCH"));
        }
        Ok(())
    }
    pub fn verify(&self) -> Result<()> {
        let ok: String = self
            .0
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(io)?;
        let v = self.load()?;
        if ok != "ok"
            || v.order.len() != v.cards.len()
            || v.order.iter().any(|k| !v.cards.contains_key(k))
            || v.desks.is_empty()
        {
            return Err(error("INTEGRITY"));
        }
        let mut s = self.0.prepare("SELECT id,bytes FROM assets").map_err(io)?;
        let mut rows = s.query([]).map_err(io)?;
        while let Some(row) = rows.next().map_err(io)? {
            if row.get::<_, String>(0).map_err(io)? != hash(&row.get::<_, Vec<u8>>(1).map_err(io)?)
            {
                return Err(error("ASSET_INTEGRITY"));
            }
        }
        Ok(())
    }
    pub fn reset_epoch(&mut self) -> Result<()> {
        let mut v = self.load()?;
        v.epoch = inkthread_application::id();
        self.0
            .execute("UPDATE state SET body=?", [encode(&v)?])
            .map_err(io)?;
        Ok(())
    }
}
impl Repository for Store {
    fn load(&self) -> Result<View> {
        let s: String = self
            .0
            .query_row("SELECT body FROM state", [], |r| r.get(0))
            .map_err(io)?;
        serde_json::from_str(&s).map_err(io)
    }
    fn asset(&self, key: &str) -> Result<Vec<u8>> {
        self.0
            .query_row("SELECT bytes FROM assets WHERE id=?", [key], |r| r.get(0))
            .map_err(|_| error("MISSING_ASSET"))
    }
    fn receipt(&self, op: &str, digest: &str) -> Result<Option<V>> {
        let row: Option<(String, String)> = self
            .0
            .query_row("SELECT digest,reply FROM receipts WHERE op=?", [op], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(io)?;
        match row {
            None => Ok(None),
            Some((d, s)) if d == digest => Ok(Some(serde_json::from_str(&s).map_err(io)?)),
            _ => Err(error("OPERATION_REUSED")),
        }
    }
    fn history(&self, key: &str, rev: Option<u64>, offset: usize) -> Result<Vec<V>> {
        let mut stmt=self.0.prepare("SELECT record FROM history WHERE id=? AND (?2 IS NULL OR rev=?2) ORDER BY rev DESC LIMIT 40 OFFSET ?3").map_err(io)?;
        stmt.query_map(params![key, rev, offset], |r| r.get::<_, String>(0))
            .map_err(io)?
            .map(|s| serde_json::from_str(&s.map_err(io)?).map_err(io))
            .collect()
    }
    fn changes(&self, since: u64) -> Result<Vec<V>> {
        let mut stmt = self
            .0
            .prepare("SELECT delta FROM changes WHERE seq>? ORDER BY seq LIMIT 100")
            .map_err(io)?;
        stmt.query_map([since], |r| r.get::<_, String>(0))
            .map_err(io)?
            .map(|s| serde_json::from_str(&s.map_err(io)?).map_err(io))
            .collect()
    }
    fn commit(&mut self, old: &View, new: &View, c: Commit) -> Result<()> {
        let tx = self.0.transaction().map_err(io)?;
        if old.seq != new.seq {
            if tx
                .execute(
                    "UPDATE state SET seq=?,body=? WHERE seq=?",
                    params![new.seq, encode(new)?, old.seq],
                )
                .map_err(io)?
                != 1
            {
                return Err(error("STALE_INSTANCE"));
            }
            let delta = new.changes(old);
            tx.execute(
                "INSERT INTO changes VALUES(?,?)",
                params![new.seq, encode(&delta)?],
            )
            .map_err(io)?;
            tx.execute(
                "DELETE FROM changes WHERE seq<=?",
                [new.seq.saturating_sub(100)],
            )
            .map_err(io)?;
            tx.execute(
                "INSERT INTO audit VALUES(?,?,?,?,?,?)",
                params![
                    new.seq,
                    c.op,
                    c.kind,
                    c.source,
                    c.time,
                    c.receipt["id"].as_str()
                ],
            )
            .map_err(io)?;
            for (id, card) in &new.cards {
                if old.cards.get(id) != Some(card) {
                    tx.execute(
                        "INSERT INTO history VALUES(?,?,?)",
                        params![
                            id,
                            card.revision,
                            encode(
                                &json!({"card":card,"time":c.time,"source":c.source,"op":c.op})
                            )?
                        ],
                    )
                    .map_err(io)?;
                }
            }
            if old.boxes != new.boxes
                || old.desks != new.desks
                || old.order != new.order
                || old.settings != new.settings
            {
                tx.execute("INSERT INTO objects VALUES(?,?)",params![new.seq,encode(&json!({"boxes":new.boxes,"desks":new.desks,"order":new.order,"settings":new.settings}))?]).map_err(io)?;
            }
            for (id, bytes) in c.assets {
                tx.execute(
                    "INSERT OR IGNORE INTO assets VALUES(?,?)",
                    params![id, bytes],
                )
                .map_err(io)?;
            }
            if c.purge {
                for k in old.cards.keys().filter(|k| !new.cards.contains_key(*k)) {
                    tx.execute("DELETE FROM history WHERE id=?", [k])
                        .map_err(io)?;
                }
                tx.execute_batch("DELETE FROM changes; DELETE FROM objects WHERE seq < (SELECT max(seq) FROM objects);
 DELETE FROM assets WHERE NOT EXISTS (SELECT 1 FROM history WHERE instr(record,'asset:'||assets.id)>0);").map_err(io)?;
            }
        }
        tx.execute(
            "INSERT INTO receipts VALUES(?,?,?)",
            params![c.op, c.digest, encode(c.receipt)?],
        )
        .map_err(io)?;
        tx.commit().map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkthread_application::Engine;
    #[test]
    fn expired_lease_cannot_release_or_write_after_takeover() {
        let mut e = Engine::open(Store::new(Path::new(":memory:"), None, true).unwrap()).unwrap();
        let key = e.view.order[0].clone();
        let acquire = json!({"type":"lease_acquire","id":key});
        let old = e.run("first", "one", 0, &acquire).unwrap();
        let new = e.run("second", "two", 60, &acquire).unwrap();
        for kind in ["lease_release", "card_update"] {
            let q = json!({"type":kind,"lease":old["lease"],"base_revision":0,"id":key,"operation_id":"late","title":"late"});
            assert_eq!(e.run("first", "one", 61, &q), Err(error("LEASE_LOST")));
        }
        let q = json!({"type":"card_update","lease":new["lease"],"base_revision":0,"id":key,"operation_id":"valid","title":"new"});
        e.run("second", "two", 61, &q).unwrap();
        assert_eq!(e.view.cards[&key].title, "new");
    }
    #[test]
    fn transaction_failure_preserves_snapshot_and_retry() {
        let mut e = Engine::open(Store::new(Path::new(":memory:"), None, true).unwrap()).unwrap();
        let q = json!({"type":"card_create","operation_id":"save","front":"字".repeat(302),"continue":true});
        e.repo.0.execute_batch("CREATE TRIGGER abort_receipt BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT,'fail'); END").unwrap();
        assert!(e.run("a", "a", 0, &q).is_err());
        assert_eq!(e.view.seq, 0);
        assert_eq!(e.repo.load().unwrap(), e.view);
        e.repo
            .0
            .execute_batch("DROP TRIGGER abort_receipt")
            .unwrap();
        e.run("a", "a", 1, &q).unwrap();
        assert_eq!(e.view.cards.len(), 3);
    }
}
