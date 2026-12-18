//! Server-side projection. Persist each accepted transition before exposing it
//! or acknowledging the node. Rebuild administrative state, never freshness.
use crate::store::{Record, Store};
use giro_state::{Bed, BedState, Input, Observation, StateConfig};
use giro_wire::Result;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const STALE_MS: u64 = 4_000;

#[derive(Clone)]
struct Projection {
    bed: Bed,
    since: u64,
    seq: u64,
    telemetry: Option<Value>,
    last_seen: Option<u64>,
    vacant_since: Option<u64>,
}

fn state_name(state: BedState) -> &'static str {
    match state {
        BedState::Available => "Available",
        BedState::Reserved => "Reserved",
        BedState::Occupied => "Occupied",
        BedState::OccupiedAbsent { .. } => "OccupiedAbsent",
        BedState::CleaningPending => "CleaningPending",
        BedState::Cleaning { .. } => "Cleaning",
        BedState::Blocked => "Blocked",
    }
}

impl Projection {
    fn new(config: StateConfig, since: u64, seq: u64) -> Self {
        Self {
            bed: Bed::new(config),
            since,
            seq,
            telemetry: None,
            last_seen: None,
            vacant_since: None,
        }
    }

    fn invalidate(&mut self) {
        self.last_seen = None;
        self.vacant_since = None;
        self.bed.observation = Observation::Unknown;
    }

    fn snapshot(&self, name: &str) -> Value {
        json!({"bed":name, "state":state_name(self.bed.state), "since":self.since,
            "observation":format!("{:?}",self.bed.observation), "seq":self.seq,
            "online": self.last_seen.is_some(), "telemetry":self.telemetry})
    }

    fn apply(&mut self, event: &mut Record, input: Input) -> bool {
        let previous = self.bed.state;
        let Ok(outcome) = self.bed.apply(event.ts, input) else {
            return false;
        };
        if state_name(previous) != state_name(outcome.to) {
            self.since = event.ts;
        }
        let alerts: Vec<_> = outcome.alerts.iter().map(|a| format!("{a:?}")).collect();
        event.data["alerts"] = json!(alerts);
        if let BedState::Cleaning { .. } = previous {
            if matches!(input, Input::Block | Input::BadgeTap { .. }) {
                cleaning_details(event, previous);
                event.data["result"] = json!(match outcome.to {
                    BedState::Available => "completed",
                    BedState::Blocked => "interrupted",
                    _ => "refused",
                });
            }
        } else if let Input::BadgeTap { .. } = input {
            event.data["result"] = json!("started");
        }
        true
    }
}

fn cleaning_details(event: &mut Record, state: BedState) {
    if let BedState::Cleaning { started_at, staff } = state {
        event.data["started_at"] = json!(started_at);
        event.data["duration_ms"] = json!(event.ts.saturating_sub(started_at));
        event.data["responsible"] = json!(staff);
    }
}

pub struct Ward {
    pub store: Store,
    beds: BTreeMap<String, Projection>,
    config: StateConfig,
    reset_at: u64,
}

fn record(name: &str, ts: u64, kind: &str, data: Value) -> Record {
    Record {
        bed: name.into(),
        seq: None,
        ts,
        kind: kind.into(),
        data,
    }
}

fn occupied_input(occupied: bool) -> Input {
    if occupied {
        Input::OccupancyDetected
    } else {
        Input::VacancyDetected
    }
}

impl Ward {
    pub fn new(store: Store, count: u8, config: StateConfig, now: u64) -> Result<Self> {
        let beds = (1..=count)
            .map(|i| (format!("bed-{i:02}"), Projection::new(config, now, 0)))
            .collect();
        let mut ward = Self {
            store,
            beds,
            config,
            reset_at: 0,
        };
        for rec in ward.store.replay()? {
            if rec.kind == "reset" {
                ward.restore_reset(&rec);
            } else if let Some(p) = ward.beds.get_mut(&rec.bed) {
                if let Some(state) = rec.data.get("projection") {
                    p.bed.state = serde_json::from_value(state.clone())?;
                    p.since = rec.data["since"]
                        .as_u64()
                        .ok_or("missing state timestamp")?;
                }
                if let Some(seq) = rec.seq {
                    p.seq = seq;
                }
            }
        }
        Ok(ward)
    }

    pub fn snapshots(&self) -> Vec<Value> {
        self.beds.iter().map(|(name, p)| p.snapshot(name)).collect()
    }

    pub fn disconnect(&mut self) {
        for p in self.beds.values_mut() {
            p.invalidate();
        }
    }

    fn restore_reset(&mut self, rec: &Record) {
        self.reset_at = rec.ts;
        for (name, p) in &mut self.beds {
            let seq = rec.data["sequences"][name].as_u64().unwrap_or(0);
            *p = Projection::new(self.config, rec.ts, seq.max(p.seq));
        }
    }

    #[cfg(test)]
    pub fn demo(&mut self, now: u64, request: Value, response: &Value) -> Result<()> {
        self.demo_as(now, request, response, "test")
    }

    pub fn demo_as(
        &mut self,
        now: u64,
        mut request: Value,
        response: &Value,
        actor: &str,
    ) -> Result<()> {
        let name = request["bed"].as_str().unwrap_or("*").to_owned();
        if request["action"] == "reset" {
            let rec = record(
                "*",
                now,
                "reset",
                json!({"sequences":response["sequences"],"actor":actor}),
            );
            self.store.append(&rec)?;
            self.restore_reset(&rec);
        } else {
            request
                .as_object_mut()
                .ok_or("invalid demo action")?
                .remove("badge_id");
            request["actor"] = json!(actor);
            if let Some(target) = response.get("target_bed") {
                request["target_bed"] = target.clone();
            }
            self.store.append(&record(&name, now, "demo", request))?;
        }
        Ok(())
    }

    fn save(&mut self, mut event: Record, next: Projection) -> Result<()> {
        event.data["projection"] = json!(next.bed.state);
        event.data["since"] = json!(next.since);
        self.store.append(&event)?;
        self.beds.insert(event.bed, next);
        Ok(())
    }

    #[cfg(test)]
    pub fn command(&mut self, name: &str, now: u64, action: &str) -> Result<Option<Value>> {
        self.command_as(name, now, action, "test")
    }

    pub fn command_as(
        &mut self,
        name: &str,
        now: u64,
        action: &str,
        actor: &str,
    ) -> Result<Option<Value>> {
        let input = match action {
            "reserve" => Input::Reserve,
            "cancel" => Input::CancelReservation,
            "discharge" => Input::Discharge,
            "block" => Input::Block,
            "unblock" => Input::Unblock,
            _ => return Ok(None),
        };
        let Some(mut next) = self.beds.get(name).cloned() else {
            return Ok(None);
        };
        let mut event = record(name, now, "command", json!({"action":action,"actor":actor}));
        if !next.apply(&mut event, input) {
            return Ok(None);
        }
        let snapshot = next.snapshot(name);
        self.save(event, next)?;
        Ok(Some(snapshot))
    }

    pub fn tick(&mut self, now: u64) -> Result<()> {
        let mut changes = Vec::new();
        for (name, p) in &mut self.beds {
            if p.last_seen
                .is_some_and(|ts| now.saturating_sub(ts) > STALE_MS)
            {
                p.invalidate();
            }
            if let BedState::OccupiedAbsent { alerted: false, .. } = p.bed.state {
                let mut next = p.clone();
                let mut event = record(name, now, "tick", json!({}));
                if next.apply(&mut event, Input::Tick) && next.bed.state != p.bed.state {
                    changes.push((event, next));
                }
            }
        }
        for (event, next) in changes {
            self.save(event, next)?;
        }
        Ok(())
    }

    fn telemetry(&mut self, name: &str, ts: u64, seq: u64, data: Value, now: u64) -> Result<()> {
        let mut next = self.beds[name].clone();
        if ts < self.reset_at
            || now.abs_diff(ts) > STALE_MS
            || seq < next.seq
            || next
                .telemetry
                .as_ref()
                .and_then(|t| t["ts"].as_u64())
                .is_some_and(|last| ts <= last)
        {
            return Ok(());
        }
        let occupied = data["occupied"].as_bool().ok_or("invalid telemetry")?;
        let valid = data["score"]
            .as_f64()
            .is_some_and(|v| (0.0..=1.0).contains(&v))
            && (occupied || data["vacancy_confirmed"] == true);
        let input = if valid {
            occupied_input(occupied)
        } else {
            Input::ObservationLost
        };
        let mut event = record(
            name,
            ts,
            "observation",
            json!({"occupied":occupied,"valid":valid}),
        );
        let previous = next.bed.observation;
        next.apply(&mut event, input);
        next.last_seen = Some(ts);
        if valid && !occupied {
            next.vacant_since.get_or_insert(ts);
        } else {
            next.vacant_since = None;
        }
        next.telemetry = Some(data);
        if previous == next.bed.observation {
            self.beds.insert(name.to_owned(), next);
        } else {
            self.save(event, next)?;
        }
        Ok(())
    }

    /// Return a sequence number only after its durable decision has committed.
    pub fn ingest(
        &mut self,
        name: &str,
        kind: &str,
        payload: &[u8],
        now: u64,
    ) -> Result<Option<u64>> {
        let Some(mut next) = self.beds.get(name).cloned() else {
            return Ok(None);
        };
        if kind == "status" {
            if payload == b"offline" {
                self.beds.get_mut(name).unwrap().invalidate();
            }
            return Ok(None);
        }
        let data: Value = serde_json::from_slice(payload)?;
        let seq = data["seq"].as_u64().ok_or("missing sequence")?;
        let ts = data["ts"].as_u64().ok_or("missing timestamp")?;
        if kind == "telemetry" {
            self.telemetry(name, ts, seq, data, now)?;
            return Ok(None);
        }
        if !matches!(kind, "badge" | "occupancy") {
            return Ok(None);
        }
        if seq <= next.seq {
            self.store.append(&record(
                name,
                now,
                "replay",
                json!({"received":seq,"last":next.seq,"topic":kind}),
            ))?;
            return Ok(Some(seq));
        }
        if ts > now.saturating_add(STALE_MS) {
            return Err("future timestamp".into());
        }
        let mut event = record(name, ts, kind, json!({}));
        event.seq = Some(seq);
        if seq > next.seq + 1 {
            event.data["gap"] = json!(seq - next.seq - 1);
        }
        next.seq = seq;
        if kind == "occupancy" {
            let occupied = data["occupied"].as_bool().ok_or("invalid occupancy")?;
            event.data["occupied"] = json!(occupied);
            event.data["score"] = data["score"].clone();
            if ts < next.since || next.last_seen.is_some_and(|last| ts < last) {
                event.data["historical"] = json!(true);
            } else {
                next.apply(&mut event, occupied_input(occupied));
                next.vacant_since = None;
                if now.abs_diff(ts) > STALE_MS || next.last_seen.is_none() {
                    next.invalidate();
                }
            }
        } else {
            let badge = data["badge_id"].as_u64().ok_or("invalid badge")?;
            let hash = Sha256::digest(format!("giro-demo-staff-{badge}"));
            let staff = u32::from_be_bytes(hash[..4].try_into()?);
            event.data["staff"] = json!(staff);
            let current = ts >= next.since
                && next.last_seen.is_some_and(|t| now.abs_diff(t) <= STALE_MS)
                && now.abs_diff(ts) <= STALE_MS
                && !data["offline"].as_bool().unwrap_or(false);
            let confirmed = next.vacant_since.is_some_and(|t| ts >= t);
            if !current || (next.bed.observation == Observation::Vacant && !confirmed) {
                cleaning_details(&mut event, next.bed.state);
                event.data["result"] = json!("refused");
                event.data["alerts"] = json!(["CleaningObservationUnknown"]);
            } else if !next.apply(&mut event, Input::BadgeTap { staff }) {
                event.data["result"] = json!("refused");
                event.data["alerts"] = json!(["InvalidBadgeState"]);
            }
        }
        self.save(event, next)?;
        Ok(Some(seq))
    }
}

#[cfg(test)]
mod tests;
