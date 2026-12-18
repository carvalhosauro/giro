//! Durable store-and-forward for a single simulated bed. Telemetry is ephemeral.

use std::path::Path;

use giro_wire::Result;
use rusqlite::{Connection, Transaction, params};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub topic: String,
    pub seq: u64,
    pub ts: u64,
    pub data: Value,
}

pub struct Outbox {
    db: Connection,
    capacity: usize,
}

impl Outbox {
    /// Open this bed's database and enforce the configured capacity on restart.
    ///
    /// # Errors
    /// Returns an error for zero capacity or a database failure.
    pub fn open(path: &Path, capacity: usize) -> Result<Self> {
        if capacity == 0 {
            return Err("A capacidade da fila deve ser positiva".into());
        }
        let mut db = Connection::open(path)?;
        let tx = db.transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS counters (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                last_seq INTEGER NOT NULL,
                dropped INTEGER NOT NULL
            ) STRICT;
            INSERT OR IGNORE INTO counters VALUES (1, 0, 0);
            CREATE TABLE IF NOT EXISTS pending (
                seq INTEGER PRIMARY KEY,
                topic TEXT NOT NULL CHECK (topic IN ('occupancy', 'badge')),
                ts INTEGER NOT NULL,
                data TEXT NOT NULL
            ) STRICT;",
        )?;
        Self::trim(&tx, capacity)?;
        tx.commit()?;
        Ok(Self { db, capacity })
    }

    // Keep the newest occupancy events first, then fill spare slots with badges.
    fn trim(tx: &Transaction<'_>, capacity: usize) -> Result<()> {
        let dropped = tx.execute(
            "DELETE FROM pending WHERE seq IN (
                SELECT seq FROM pending
                ORDER BY (topic = 'occupancy') DESC, seq DESC
                LIMIT -1 OFFSET ?1
            )",
            [i64::try_from(capacity)?],
        )?;
        if dropped > 0 {
            tx.execute(
                "UPDATE counters SET dropped = dropped + ?1",
                [i64::try_from(dropped)?],
            )?;
        }
        Ok(())
    }

    /// Atomically allocate a sequence and retain the event subject to priority.
    /// Even a badge evicted immediately on overflow consumes its sequence.
    ///
    /// # Errors
    /// Returns an error for an unsupported topic, serialization or storage failure.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "The caller transfers ownership of the payload to the queue."
    )]
    pub fn enqueue(&mut self, topic: &str, ts: u64, data: Value) -> Result<u64> {
        let payload = serde_json::to_string(&data)?;
        let tx = self.db.transaction()?;
        let seq: i64 = tx.query_row(
            "UPDATE counters SET last_seq = last_seq + 1 RETURNING last_seq",
            [],
            |row| row.get(0),
        )?;
        tx.execute(
            "INSERT INTO pending (seq, topic, ts, data) VALUES (?1, ?2, ?3, ?4)",
            params![seq, topic, i64::try_from(ts)?, payload],
        )?;
        Self::trim(&tx, self.capacity)?;
        let seq = u64::try_from(seq)?;
        tx.commit()?;
        Ok(seq)
    }

    /// Read unacknowledged events in publication order.
    ///
    /// # Errors
    /// Returns an error if a row cannot be read or its JSON is invalid.
    pub fn pending(&self) -> Result<Vec<Pending>> {
        let mut stmt = self
            .db
            .prepare("SELECT topic, seq, ts, data FROM pending ORDER BY seq")?;
        let mut rows = stmt.query([])?;
        let mut events = Vec::new();
        while let Some(row) = rows.next()? {
            events.push(Pending {
                topic: row.get(0)?,
                seq: row.get::<_, i64>(1)?.try_into()?,
                ts: row.get::<_, i64>(2)?.try_into()?,
                data: serde_json::from_str(row.get_ref(3)?.as_str()?)?,
            });
        }
        Ok(events)
    }

    /// Remove exactly one event. Unknown or repeated acknowledgements are harmless.
    ///
    /// # Errors
    /// Returns an error if the deletion fails.
    pub fn ack(&mut self, seq: u64) -> Result<()> {
        if let Ok(seq) = i64::try_from(seq) {
            self.db
                .execute("DELETE FROM pending WHERE seq = ?1", [seq])?;
        }
        Ok(())
    }

    /// # Errors
    /// Returns an error if the sequence counter cannot be read.
    pub fn last_seq(&self) -> Result<u64> {
        let seq: i64 = self
            .db
            .query_row("SELECT last_seq FROM counters", [], |row| row.get(0))?;
        Ok(seq.try_into()?)
    }

    /// # Errors
    /// Returns an error if the cumulative overflow counter cannot be read.
    pub fn dropped(&self) -> Result<u64> {
        let count: i64 = self
            .db
            .query_row("SELECT dropped FROM counters", [], |row| row.get(0))?;
        Ok(count.try_into()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sequences(outbox: &Outbox) -> Result<Vec<u64>> {
        Ok(outbox.pending()?.iter().map(|e| e.seq).collect())
    }

    #[test]
    fn reboot_preserves_unacked_payloads_counters_and_sequence() -> Result<()> {
        let path = std::env::temp_dir().join(format!("giro-outbox-{}.db", std::process::id()));
        let data = json!({"occupied":true,"score":0.95});
        {
            let mut q = Outbox::open(&path, 2)?;
            assert_eq!(q.last_seq()?, 0);
            assert_eq!(q.enqueue("occupancy", 100, data.clone())?, 1);
            q.enqueue("badge", 101, json!({"badge_id":7}))?;
            q.enqueue("badge", 102, json!({"badge_id":8}))?;
            q.ack(3)?;
        }
        {
            let mut q = Outbox::open(&path, 2)?;
            assert_eq!(q.last_seq()?, 3);
            assert_eq!(q.dropped()?, 1);
            assert_eq!(
                q.pending()?,
                [Pending {
                    topic: "occupancy".into(),
                    seq: 1,
                    ts: 100,
                    data
                }]
            );
            q.ack(1)?;
        }
        {
            let mut q = Outbox::open(&path, 2)?;
            assert_eq!(q.pending()?, Vec::<Pending>::new());
            assert_eq!(q.enqueue("badge", 50, json!({"badge_id":9}))?, 4);
        }
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn reducing_capacity_on_restart_applies_the_same_priority() -> Result<()> {
        let path =
            std::env::temp_dir().join(format!("giro-outbox-resize-{}.db", std::process::id()));
        assert!(Outbox::open(&path, 0).is_err());
        {
            let mut q = Outbox::open(&path, 3)?;
            q.enqueue("occupancy", 1, json!({"occupied": true}))?;
            q.enqueue("badge", 2, json!({"badge_id": 7}))?;
            q.enqueue("badge", 3, json!({"badge_id": 8}))?;
        }
        {
            let q = Outbox::open(&path, 1)?;
            assert_eq!(sequences(&q)?, [1]);
            assert_eq!(q.last_seq()?, 3);
            assert_eq!(q.dropped()?, 2);
        }
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn ack_is_exact_and_idempotent() -> Result<()> {
        let mut q = Outbox::open(Path::new(":memory:"), 3)?;
        for ts in 1..=3 {
            q.enqueue("occupancy", ts, json!({"occupied":true}))?;
        }
        q.ack(2)?;
        q.ack(2)?;
        q.ack(99)?;
        q.ack(u64::MAX)?;
        assert_eq!(sequences(&q)?, [1, 3]);
        assert_eq!(q.dropped()?, 0);
        Ok(())
    }

    #[test]
    fn overflow_evicts_badges_before_occupancy_and_oldest_first() -> Result<()> {
        let mut q = Outbox::open(Path::new(":memory:"), 2)?;
        q.enqueue("occupancy", 1, json!({"occupied":true}))?;
        q.enqueue("badge", 2, json!({"badge_id":7}))?;
        q.enqueue("occupancy", 3, json!({"occupied":false}))?;
        assert_eq!(sequences(&q)?, [1, 3]);
        assert_eq!(q.enqueue("badge", 4, json!({"badge_id":8}))?, 4);
        assert_eq!(sequences(&q)?, [1, 3]);
        q.enqueue("occupancy", 5, json!({"occupied":true}))?;
        assert_eq!(sequences(&q)?, [3, 5]);
        assert_eq!(q.dropped()?, 3);
        Ok(())
    }

    #[test]
    fn failed_insert_does_not_consume_a_sequence_or_evict_an_event() -> Result<()> {
        let mut q = Outbox::open(Path::new(":memory:"), 1)?;
        q.enqueue("badge", 1, json!({"badge_id":7}))?;
        assert!(q.enqueue("telemetry", 2, json!({})).is_err());
        assert!(q.enqueue("occupancy", u64::MAX, json!({})).is_err());
        assert_eq!(sequences(&q)?, [1]);
        assert_eq!(q.last_seq()?, 1);
        assert_eq!(q.dropped()?, 0);
        assert_eq!(q.enqueue("occupancy", 3, json!({"occupied":false}))?, 2);
        Ok(())
    }
}
