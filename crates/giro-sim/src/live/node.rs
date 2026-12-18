//! One autonomous bed. MQTT polling runs separately so reconnects never pause sampling.

use super::outbox::{Outbox, Pending};
use giro_core::{EdgeNode, NodeConfig, NodeOutput, Sample};
use giro_sim::{
    faults::FaultState,
    physics::{PhysicsConfig, sample_at},
    scenario::{FaultKind, FaultSpan, Pose, Target},
};
use giro_wire::{Result, connect, now_ms, topic};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rumqttc::{AsyncClient, Event, EventLoop, Incoming, QoS};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use tokio::{sync::Mutex, task::JoinHandle, time::sleep};

pub(super) type Bed = Arc<Mutex<Node>>;

pub(super) struct Node {
    id: String,
    index: u8,
    pose: Pose,
    pose_since: u64,
    nurse: bool,
    nurse_since: u64,
    decision_ts: Option<u64>,
    faults: Vec<FaultSpan>,
    fault_state: FaultState,
    rng: ChaCha8Rng,
    edge: EdgeNode,
    origin: Instant,
    outbox: Outbox,
    client: Option<AsyncClient>,
    worker: Option<JoinHandle<()>>,
    inflight: Option<Pending>,
    confirmed: Option<Pending>,
    retry_at: Instant,
    telemetry_at: Instant,
    relearn_until: Option<Instant>,
    observation_known: bool,
}

fn vacancy_confirmed(output: &NodeOutput) -> bool {
    !output.occupied
        && !output.degraded
        && output
            .score
            .is_some_and(|score| score <= NodeConfig::default().integrator.theta_off)
}

impl Node {
    pub(super) fn new(index: u8, path: &Path) -> Result<Self> {
        let origin = Instant::now();
        let ts = now_ms();
        Ok(Self {
            id: format!("bed-{index:02}"),
            index,
            pose: Pose::Empty,
            pose_since: ts,
            nurse: false,
            nurse_since: ts,
            decision_ts: None,
            faults: Vec::new(),
            fault_state: FaultState::new(),
            rng: ChaCha8Rng::seed_from_u64(index.into()),
            edge: EdgeNode::new(NodeConfig::default()),
            origin,
            outbox: Outbox::open(path, 256)?,
            client: None,
            worker: None,
            inflight: None,
            confirmed: None,
            retry_at: origin,
            telemetry_at: origin,
            relearn_until: None,
            observation_known: false,
        })
    }

    pub(super) fn restart(&mut self, bed: &Bed) -> Result<()> {
        let (client, events) = connect(
            &self.id,
            "localhost",
            super::BASE_PORT + u16::from(self.index),
        )?;
        if let Some(worker) = self.worker.take() {
            worker.abort();
            self.reboot_edge(Instant::now());
        }
        self.client = None;
        self.inflight = None;
        self.worker = Some(tokio::spawn(poll_broker(
            Arc::downgrade(bed),
            client,
            events,
        )));
        Ok(())
    }

    fn reboot_edge(&mut self, now: Instant) {
        let cfg = NodeConfig::default();
        self.edge = EdgeNode::new(cfg);
        self.decision_ts = None;
        self.observation_known = false;
        self.relearn_until = Some(now + Duration::from_millis(cfg.integrator.t_on_ms));
    }

    pub(super) fn set_pose(&mut self, pose: Pose, ts: u64) -> u64 {
        if self.pose != pose {
            self.pose = pose;
            self.pose_since = ts;
        }
        self.pose_since
    }

    pub(super) fn set_nurse(&mut self, enabled: bool, ts: u64) {
        if self.nurse != enabled {
            self.nurse = enabled;
            self.nurse_since = ts;
        }
    }

    fn reset_inputs(&mut self, ts: u64) {
        self.pose = Pose::Empty;
        self.pose_since = ts;
        self.nurse = false;
        self.nurse_since = ts;
        self.faults.clear();
        self.fault_state = FaultState::new();
        self.rng = ChaCha8Rng::seed_from_u64(self.index.into());
        self.origin = Instant::now();
    }

    pub(super) fn reset(&mut self, bed: &Bed) -> Result<u64> {
        for item in self.outbox.pending()? {
            self.outbox.ack(item.seq)?;
        }
        self.reset_inputs(now_ms());
        self.confirmed = None;
        self.restart(bed)?;
        self.relearn_until = None;
        self.outbox.last_seq()
    }

    pub(super) fn snapshot(&self, enabled: bool) -> Result<Value> {
        let mut faults = json!({});
        for fault in &self.faults {
            faults[serde_json::to_value(fault.target)?
                .as_str()
                .unwrap_or_default()] = json!(fault.kind);
        }
        Ok(json!({
            "bed":self.id, "pose":self.pose, "nurse":self.nurse, "faults":faults,
            "pose_since":self.pose_since, "nurse_since":self.nurse_since,
            "pending":self.outbox.pending()?.len(), "connected": enabled && self.client.is_some(),
        }))
    }

    pub(super) fn fault(&mut self, target: Target, kind: Option<FaultKind>) {
        self.faults.retain(|f| f.target != target);
        if let Some(kind) = kind {
            self.faults.push(FaultSpan {
                target,
                kind,
                from_s: self.origin.elapsed().as_secs_f32(),
                to_s: None,
            });
        }
    }

    pub(super) fn badge(&mut self, badge_id: u32, enabled: bool) -> Result<u64> {
        let offline = !enabled
            || self.client.is_none()
            || !self.observation_known
            || self.relearn_until.is_some();
        self.outbox.enqueue(
            "badge",
            now_ms(),
            json!({"badge_id":badge_id, "offline":offline}),
        )
    }

    pub(super) fn replay(&self) -> Result<bool> {
        if let (Some(client), Some(event)) = (&self.client, &self.confirmed) {
            self.publish_event(client, event)?;
            return Ok(true);
        }
        Ok(false)
    }

    // A fixed negative ACL test. No sequence or occupancy value, so the server
    // cannot interpret this as a real transition even if the ACL is misconfigured.
    pub(super) fn forge(&self) -> Result<Option<&'static str>> {
        let Some(client) = &self.client else {
            return Ok(None);
        };
        let target = if self.index == 1 { "bed-02" } else { "bed-01" };
        client.try_publish(
            topic(target, "occupancy"),
            QoS::AtLeastOnce,
            false,
            r#"{"probe":"acl-check"}"#,
        )?;
        // try_publish confirms local queuing only.
        Ok(Some(target))
    }

    pub(super) fn tick(&mut self, now: Instant) -> Result<()> {
        let elapsed = now.saturating_duration_since(self.origin);
        let seconds = elapsed.as_secs_f32();
        let raw = sample_at(
            seconds,
            self.pose,
            self.nurse,
            &PhysicsConfig::default(),
            &mut self.rng,
        );
        let sample = self
            .fault_state
            .apply(seconds, &self.faults, raw, &mut self.rng);
        let output = self.edge.step(elapsed.as_millis().try_into()?, &sample);
        self.observation_known = output.occupied || vacancy_confirmed(&output);
        // Avoid announcing the integrator's initial false state as a vacancy on reboot.
        if let Some(until) = self.relearn_until
            && (output.occupied
                || (now >= until
                    && output
                        .score
                        .is_some_and(|s| s <= NodeConfig::default().integrator.theta_off)))
        {
            self.relearn_until = None;
        }
        if output.changed {
            let ts = now_ms();
            self.decision_ts = Some(ts);
            self.outbox.enqueue(
                "occupancy",
                ts,
                json!({"occupied":output.occupied, "score":output.score}),
            )?;
        }
        if self.client.is_some() {
            self.deliver(now, sample, output)?;
        }
        Ok(())
    }

    fn publish_event(&self, client: &AsyncClient, event: &Pending) -> Result<()> {
        let mut data = event.data.clone();
        data["seq"] = json!(event.seq);
        data["ts"] = json!(event.ts);
        client.try_publish(
            topic(&self.id, &event.topic),
            QoS::AtLeastOnce,
            false,
            serde_json::to_vec(&data)?,
        )?;
        Ok(())
    }

    // Keep one durable event in flight until the server acknowledges its exact seq.
    fn deliver(&mut self, now: Instant, sample: Sample, output: NodeOutput) -> Result<()> {
        let Some(client) = &self.client else {
            return Ok(());
        };
        if self.inflight.is_some() && now < self.retry_at {
            return Ok(());
        }
        if let Some(event) = self.outbox.pending()?.into_iter().next() {
            self.publish_event(client, &event)?;
            self.inflight = Some(event);
            self.retry_at = now + Duration::from_secs(2);
        } else if self.relearn_until.is_none() && now >= self.telemetry_at {
            let radar = sample
                .radar
                .map(|r| json!({"presence":r.presence,"moving":r.moving}));
            let telemetry = json!({
                "seq":self.outbox.last_seq()?, "ts":now_ms(), "occupied":output.occupied,
                "decision_ts": self.decision_ts,
                "vacancy_confirmed": vacancy_confirmed(&output),
                "score":output.score, "pressure":sample.pressure, "radar":radar,
                "health":output.health.map(|h|format!("{h:?}")), "evidence_ms":output.evidence_ms,
                "degraded":output.degraded, "dropped":self.outbox.dropped()?,
            });
            client.try_publish(
                topic(&self.id, "telemetry"),
                QoS::AtMostOnce,
                false,
                serde_json::to_vec(&telemetry)?,
            )?;
            self.telemetry_at = now + Duration::from_secs(1);
        }
        Ok(())
    }

    fn acknowledge(&mut self, seq: u64) -> Result<()> {
        if self.inflight.as_ref().is_some_and(|item| item.seq == seq) {
            self.outbox.ack(seq)?;
            self.confirmed = self.inflight.take();
        }
        Ok(())
    }
}

async fn poll_broker(bed: Weak<Mutex<Node>>, client: AsyncClient, mut events: EventLoop) {
    loop {
        let event = events.poll().await;
        let Some(bed) = bed.upgrade() else { return };
        match event {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                let mut node = bed.lock().await;
                let qos = QoS::AtLeastOnce;
                if let Err(error) =
                    client
                        .try_subscribe(topic(&node.id, "cmd"), qos)
                        .and_then(|()| {
                            client.try_publish(topic(&node.id, "status"), qos, true, "online")
                        })
                {
                    eprintln!("{}: MQTT setup failed: {error}", node.id);
                    events.clean();
                    continue;
                }
                node.telemetry_at = Instant::now();
                node.retry_at = node.telemetry_at;
                node.client = Some(client.clone());
            }
            Ok(Event::Incoming(Incoming::Publish(message))) => {
                let mut node = bed.lock().await;
                if message.topic == topic(&node.id, "cmd")
                    && let Ok(payload) = serde_json::from_slice::<Value>(&message.payload)
                    && let Some(seq) = payload["ack"].as_u64()
                    && let Err(error) = node.acknowledge(seq)
                {
                    eprintln!("{}: ack failed: {error}", node.id);
                }
            }
            Err(error) => {
                {
                    let mut node = bed.lock().await;
                    if node.client.take().is_some() {
                        eprintln!("{}: MQTT disconnected: {error}", node.id);
                    }
                }
                // Rebuild from the durable queue, never resend a stale telemetry sample.
                events.clean();
                events.pending.clear();
                sleep(Duration::from_secs(1)).await;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rumqttc::MqttOptions;

    fn test_node() -> Result<Node> {
        Node::new(1, Path::new(":memory:"))
    }

    #[test]
    fn input_times_change_independently_and_reset_even_when_idle() -> Result<()> {
        let mut node = test_node()?;
        node.set_pose(Pose::LyingCenter, 1000);
        node.set_nurse(true, 2000);
        node.set_pose(Pose::LyingCenter, 3000);
        node.set_nurse(true, 4000);
        let snapshot = node.snapshot(false)?;
        assert_eq!(snapshot["pose_since"], 1000);
        assert_eq!(snapshot["nurse_since"], 2000);
        node.reset_inputs(5000);
        node.reset_inputs(6000);
        let idle = node.snapshot(false)?;
        assert_eq!(idle["pose"], "empty");
        assert_eq!(idle["nurse"], false);
        assert_eq!(idle["pose_since"], 6000);
        assert_eq!(idle["nurse_since"], 6000);
        Ok(())
    }

    fn next_packet(events: &mut EventLoop) -> rumqttc::Publish {
        events.clean();
        let Some(rumqttc::Request::Publish(packet)) = events.pending.pop_front() else {
            panic!("expected a queued publication");
        };
        packet
    }

    #[test]
    fn acl_check_uses_another_bed_without_creating_events() -> Result<()> {
        for (index, target) in [(1, "bed-02"), (2, "bed-01"), (10, "bed-01")] {
            let mut node = Node::new(index, Path::new(":memory:"))?;
            assert_eq!(node.forge()?, None);
            let (client, mut events) =
                AsyncClient::new(MqttOptions::new("test", "localhost", 18881), 10);
            node.client = Some(client);
            let before = node.snapshot(true)?;
            assert_eq!(node.forge()?, Some(target));
            let packet = next_packet(&mut events);
            assert_eq!(packet.topic, topic(target, "occupancy"));
            assert!(!packet.retain);
            let payload: Value = serde_json::from_slice(&packet.payload)?;
            assert!(payload.get("seq").is_none() && payload.get("occupied").is_none());
            assert_eq!(node.outbox.last_seq()?, 0);
            assert_eq!(node.snapshot(true)?, before);
        }
        Ok(())
    }

    #[test]
    fn telemetry_carries_the_last_edge_transition_timestamp() -> Result<()> {
        let mut node = test_node()?;
        let (client, mut events) =
            AsyncClient::new(MqttOptions::new("test", "localhost", 18881), 10);
        node.client = Some(client.clone());
        node.tick(node.origin)?;
        let initial: Value = serde_json::from_slice(&next_packet(&mut events).payload)?;
        assert_eq!(initial.get("decision_ts"), Some(&Value::Null));
        node.client = None;
        node.pose = Pose::LyingCenter;
        for step in 1..=60 {
            node.tick(node.origin + Duration::from_millis(step * 100))?;
        }
        let occupancy = node.outbox.pending()?.remove(0);
        node.outbox.ack(occupancy.seq)?;
        node.client = Some(client);
        node.tick(node.origin + Duration::from_secs(7))?;
        let occupied: Value = serde_json::from_slice(&next_packet(&mut events).payload)?;
        assert_eq!(occupied["decision_ts"], occupancy.ts);
        node.reboot_edge(node.origin + Duration::from_secs(8));
        assert_eq!(node.decision_ts, None);
        Ok(())
    }

    #[test]
    fn disconnected_bed_keeps_sensing_and_records_offline_badge() -> Result<()> {
        let mut node = test_node()?;
        node.pose = Pose::LyingCenter;
        for index in 0..=60 {
            node.tick(node.origin + Duration::from_millis(index * 100))?;
        }
        node.badge(7, true)?;
        let pending = node.outbox.pending()?;
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].topic, "occupancy");
        assert_eq!(pending[0].data["occupied"], true);
        assert_eq!(pending[1].data, json!({"badge_id":7,"offline":true}));
        assert_eq!(node.snapshot(false)?["pending"], 2);
        Ok(())
    }

    #[test]
    fn reboot_never_reports_a_transient_vacancy() -> Result<()> {
        let mut node = test_node()?;
        node.pose = Pose::LyingCenter;
        for i in 0..=60 {
            node.tick(node.origin + Duration::from_millis(i * 100))?;
        }
        assert_eq!(node.outbox.pending()?[0].data["occupied"], true);
        node.outbox.ack(1)?;
        let start = node.origin + Duration::from_secs(7);
        node.reboot_edge(start);
        let (client, _events) = AsyncClient::new(MqttOptions::new("test", "localhost", 18881), 10);
        node.client = Some(client);
        let original_deadline = node.telemetry_at;
        for i in 0..50 {
            node.tick(start + Duration::from_millis(i * 100))?;
            assert_eq!(node.telemetry_at, original_deadline);
        }
        node.badge(7, true)?;
        assert_eq!(node.outbox.pending()?[0].data["offline"], true);
        node.tick(start + Duration::from_secs(5))?;
        assert!(node.relearn_until.is_none());
        assert_eq!(node.outbox.pending()?[1].data["occupied"], true);
        Ok(())
    }

    #[test]
    fn events_are_ordered_retried_and_acknowledged_individually() -> Result<()> {
        let mut node = test_node()?;
        let (client, _events) = AsyncClient::new(MqttOptions::new("test", "localhost", 18881), 10);
        node.client = Some(client);
        node.tick(node.origin)?;
        let first = node.badge(1, true)?;
        let second = node.badge(2, false)?;
        node.tick(node.origin)?;
        let pending = node.outbox.pending()?;
        assert_eq!(pending[0].data["offline"], false);
        assert_eq!(pending[1].data["offline"], true);
        assert_eq!(node.inflight.as_ref(), Some(&pending[0]));
        assert!(!node.replay()?);
        node.acknowledge(second)?;
        let deadline = node.retry_at;
        node.tick(node.origin + Duration::from_millis(100))?;
        assert_eq!(node.retry_at, deadline);
        node.tick(deadline)?;
        assert!(node.retry_at > deadline);
        node.acknowledge(first)?;
        assert!(node.replay()?);
        node.tick(deadline + Duration::from_millis(100))?;
        node.acknowledge(first)?;
        assert_eq!(node.outbox.pending()?, pending[1..]);
        node.acknowledge(second)?;
        assert_eq!(node.outbox.pending()?, Vec::<Pending>::new());
        assert_eq!(node.outbox.last_seq()?, second);
        Ok(())
    }

    #[test]
    fn badge_requires_trustworthy_vacancy_while_connected() -> Result<()> {
        let mut node = test_node()?;
        let (client, _events) = AsyncClient::new(MqttOptions::new("test", "localhost", 18881), 10);
        node.client = Some(client);
        node.tick(node.origin)?;
        node.badge(7, true)?;
        node.pose = Pose::LyingCenter;
        node.tick(node.origin + Duration::from_millis(100))?;
        node.badge(7, true)?;
        node.pose = Pose::Empty;
        for target in [Target::A, Target::B, Target::C, Target::D] {
            node.fault(target, Some(FaultKind::Missing));
        }
        node.tick(node.origin + Duration::from_millis(200))?;
        node.badge(7, true)?;
        let pending = node.outbox.pending()?;
        assert_eq!(pending[0].data["offline"], false);
        assert_eq!(pending[1].data["offline"], true);
        assert_eq!(pending[2].data["offline"], true);
        Ok(())
    }

    #[test]
    fn faults_persist_until_replaced_or_restored() -> Result<()> {
        let mut node = test_node()?;
        node.fault(Target::A, Some(FaultKind::Noise));
        node.fault(Target::Radar, Some(FaultKind::Missing));
        node.fault(Target::A, Some(FaultKind::Stuck));
        let state = node.snapshot(true)?;
        assert_eq!(state["faults"], json!({"a":"stuck","radar":"missing"}));
        assert!(state.get("occupied").is_none());
        node.fault(Target::Radar, None);
        assert_eq!(node.snapshot(false)?["faults"], json!({"a":"stuck"}));
        Ok(())
    }
}
