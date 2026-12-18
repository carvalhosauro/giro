//! Append-only history for one local server. The hash chain and SQLite's
//! sequence counter detect edits and truncation, but a party able to rewrite
//! the entire database could also rebuild the chain.

use rusqlite::{Connection, OptionalExtension, Params, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Hash = [u8; 32];
const GENESIS: Hash = [0; 32];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub bed: String,
    pub seq: Option<u64>,
    pub ts: u64,
    pub kind: String,
    pub data: serde_json::Value,
}

pub struct Store {
    conn: Connection,
}

// Hash the original JSON bytes. Re-serializing at verification time could
// change the spelling of a number or the order of object fields.
fn digest(id: i64, prev: &Hash, payload: &str) -> Hash {
    Sha256::new()
        .chain_update(id.to_be_bytes())
        .chain_update(prev)
        .chain_update(payload.as_bytes())
        .finalize()
        .into()
}

// AUTOINCREMENT keeps its high-water mark after a tail deletion. Callers
// read the counter and last row inside the same transaction.
fn tail(conn: &Connection) -> Result<(i64, Hash)> {
    let high_water: i64 = conn.query_row(
        "SELECT COALESCE((SELECT seq FROM sqlite_sequence WHERE name='events'), 0)",
        [],
        |row| row.get(0),
    )?;
    let (id, hash) = conn
        .query_row(
            "SELECT id, hash FROM events ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .unwrap_or((0, GENESIS));
    if id != high_water {
        return Err(format!("event log ends at {id}, expected {high_water}").into());
    }
    Ok((id, hash))
}

impl Store {
    /// # Errors
    /// Refuses to start if SQLite cannot open the file or verification fails.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        // -> keeps the exact JSON digits even for sequence numbers above
        // i64::MAX. SQL NULL leaves manual events outside deduplication.
        conn.execute_batch(
            "PRAGMA recursive_triggers = ON;
             CREATE TABLE IF NOT EXISTS events (
                id INTEGER PRIMARY KEY AUTOINCREMENT CHECK(id > 0),
                payload TEXT NOT NULL,
                bed TEXT GENERATED ALWAYS AS (payload ->> '$.bed') STORED NOT NULL,
                seq TEXT GENERATED ALWAYS AS (NULLIF(payload -> '$.seq', 'null')) STORED,
                prev_hash BLOB NOT NULL CHECK(length(prev_hash) = 32),
                hash BLOB NOT NULL CHECK(length(hash) = 32),
                UNIQUE(bed, seq)
             ) STRICT;
             CREATE INDEX IF NOT EXISTS events_by_bed ON events(bed, id);
             CREATE TRIGGER IF NOT EXISTS events_no_update BEFORE UPDATE ON events
                BEGIN SELECT RAISE(ABORT, 'events are immutable'); END;
             CREATE TRIGGER IF NOT EXISTS events_no_delete BEFORE DELETE ON events
                BEGIN SELECT RAISE(ABORT, 'events are immutable'); END;",
        )?;
        let store = Self { conn };
        store.verify()?;
        Ok(store)
    }

    /// # Errors
    /// Duplicate device sequences, a missing tail or a failed write abort
    /// the transaction without consuming an id.
    pub fn append(&mut self, record: &Record) -> Result<i64> {
        let payload = serde_json::to_string(record)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (last, prev) = tail(&tx)?;
        let id = last.checked_add(1).ok_or("event id exhausted")?;
        let hash = digest(id, &prev, &payload);
        tx.execute(
            "INSERT INTO events(id, payload, prev_hash, hash) VALUES (?1, ?2, ?3, ?4)",
            params![id, payload, prev, hash],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Validate the chain in a single read snapshot. Return its length.
    ///
    /// # Errors
    /// Fails on a read error, a gap, an edited record or a broken link.
    pub fn verify(&self) -> Result<i64> {
        let tx = self.conn.unchecked_transaction()?;
        let (count, _) = tail(&tx)?;
        let mut prev = GENESIS;
        let mut stmt = tx.prepare("SELECT id, payload, prev_hash, hash FROM events ORDER BY id")?;
        let mut rows = stmt.query([])?;
        for expected in 1..=count {
            let row = rows.next()?.ok_or("missing event")?;
            let id: i64 = row.get(0)?;
            let payload = row.get_ref(1)?.as_str()?;
            let link: Hash = row.get(2)?;
            let hash: Hash = row.get(3)?;
            if id != expected || link != prev || digest(id, &prev, payload) != hash {
                return Err(format!("invalid event chain at id {expected}").into());
            }
            prev = hash;
        }
        Ok(count)
    }

    /// Return the newest records first, optionally filtered by bed.
    ///
    /// # Errors
    /// Fails if a selected row cannot be read or decoded.
    pub fn history(&self, bed: Option<&str>, limit: usize) -> Result<Vec<Record>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        match bed {
            Some(bed) => self.records(
                "SELECT payload FROM events WHERE bed = ?1 ORDER BY id DESC LIMIT ?2",
                params![bed, limit],
            ),
            None => self.records(
                "SELECT payload FROM events ORDER BY id DESC LIMIT ?1",
                [limit],
            ),
        }
    }

    /// Only expose cleaning sessions from the current demonstration.
    pub fn cleaning(
        &self,
        bed: Option<&str>,
        staff: Option<u32>,
        limit: usize,
    ) -> Result<Vec<Record>> {
        self.records(
            "SELECT payload FROM events
             WHERE id > (SELECT coalesce(max(id), 0) FROM events WHERE bed = '*' AND payload ->> '$.kind' = 'reset')
               AND (?1 IS NULL OR bed = ?1)
               AND payload ->> '$.data.result' IS NOT NULL
               AND (?2 IS NULL OR payload ->> '$.data.staff' = ?2 OR payload ->> '$.data.responsible' = ?2)
             ORDER BY id DESC LIMIT ?3",
            params![bed,staff,i64::try_from(limit)?],
        )
    }

    /// Return events in append order even when device clocks jump.
    ///
    /// # Errors
    /// Fails if any row cannot be read or decoded.
    pub fn replay(&self) -> Result<Vec<Record>> {
        self.records("SELECT payload FROM events ORDER BY id", [])
    }

    fn records(&self, sql: &str, params: impl Params) -> Result<Vec<Record>> {
        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query(params)?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            records.push(serde_json::from_str(row.get_ref(0)?.as_str()?)?);
        }
        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn record(bed: &str, seq: Option<u64>) -> Record {
        Record {
            bed: bed.into(),
            seq,
            ts: u64::MAX,
            kind: "occupancy".into(),
            data: json!({"occupied": true, "score": 0.75, "label": "leito nº 1"}),
        }
    }

    fn memory() -> Store {
        Store::open(Path::new(":memory:")).unwrap()
    }

    fn database_path() -> std::path::PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        std::env::temp_dir().join(format!(
            "giro-store-{}-{}.sqlite",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn history_is_newest_first_and_replay_uses_insertion_order_across_restarts() -> Result<()> {
        let path = database_path();
        let mut store = Store::open(&path)?;
        assert_eq!(store.verify()?, 0);
        assert_eq!(store.history(None, usize::MAX)?, []);
        let first = record("bed-01", Some(1));
        let second = record("bed-02", Some(1));
        let mut last = record("bed-01", Some(2));
        last.ts = 0;
        assert_eq!(store.append(&first)?, 1);
        assert_eq!(store.append(&second)?, 2);
        assert_eq!(store.append(&last)?, 3);
        drop(store);

        let mut store = Store::open(&path)?;
        assert_eq!(store.verify()?, 3);
        assert_eq!(store.history(None, 0)?, []);
        assert_eq!(store.history(None, 2)?, [last.clone(), second.clone()]);
        assert_eq!(store.history(Some("bed-01"), 1)?, [last.clone()]);
        assert_eq!(
            store.history(Some("bed-01"), usize::MAX)?,
            [last.clone(), first.clone()]
        );
        assert_eq!(store.history(Some("' OR 1=1 --"), usize::MAX)?, []);
        assert_eq!(store.replay()?, [first, second, last]);
        assert_eq!(store.append(&record("bed-02", None))?, 4);
        assert_eq!(store.verify()?, 4);
        drop(store);
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn duplicates_cannot_replace_events_or_advance_the_chain() -> Result<()> {
        let mut store = memory();
        let original = record("bed-01", Some(u64::MAX));
        store.append(&original)?;
        let mut repeated = original.clone();
        repeated.kind = "badge".into();
        assert!(store.append(&repeated).is_err());
        assert_eq!(store.replay()?, [original]);
        assert_eq!(store.append(&record("bed-02", Some(u64::MAX)))?, 2);
        assert_eq!(store.append(&record("bed-02", Some(u64::MAX - 1)))?, 3);
        let manual = record("bed-01", None);
        assert_eq!(store.append(&manual)?, 4);
        assert_eq!(store.append(&manual)?, 5);
        assert_eq!(store.verify()?, 5);
        Ok(())
    }

    #[test]
    fn rejects_sql_update_delete_and_replace() -> Result<()> {
        let mut store = memory();
        store.append(&record("bed-01", Some(1)))?;
        for sql in [
            "UPDATE events SET hash = zeroblob(32)",
            "DELETE FROM events",
            "INSERT OR REPLACE INTO events(id, payload, prev_hash, hash)
             SELECT id, payload, prev_hash, zeroblob(32) FROM events",
        ] {
            assert!(store.conn.execute(sql, []).is_err(), "{sql}");
        }
        assert_eq!(store.verify()?, 1);
        Ok(())
    }

    #[test]
    fn detects_edited_payload_broken_links_and_missing_events() -> Result<()> {
        for sql in [
            "UPDATE events SET payload = json_set(payload, '$.kind', 'badge') WHERE id = 1",
            "UPDATE events SET prev_hash = zeroblob(32) WHERE id = 2",
            "UPDATE events SET hash = zeroblob(32) WHERE id = 3",
            "DELETE FROM events WHERE id = 2",
            "DELETE FROM events",
        ] {
            let mut store = memory();
            for seq in 1..=3 {
                store.append(&record("bed-01", Some(seq)))?;
            }
            store
                .conn
                .execute_batch("DROP TRIGGER events_no_update; DROP TRIGGER events_no_delete;")?;
            store.conn.execute(sql, [])?;
            assert!(store.verify().is_err(), "{sql}");
        }
        Ok(())
    }

    #[test]
    fn missing_tail_blocks_verification_append_and_restart() -> Result<()> {
        let path = database_path();
        let mut store = Store::open(&path)?;
        store.append(&record("bed-01", Some(1)))?;
        store.append(&record("bed-01", Some(2)))?;
        store
            .conn
            .execute_batch("DROP TRIGGER events_no_delete; DELETE FROM events WHERE id = 2;")?;
        assert!(store.verify().is_err());
        assert!(store.append(&record("bed-01", Some(3))).is_err());
        drop(store);
        assert!(Store::open(&path).is_err());
        std::fs::remove_file(path)?;
        Ok(())
    }
}
