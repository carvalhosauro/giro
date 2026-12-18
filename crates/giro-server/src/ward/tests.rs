use super::*;
use std::path::Path;

const NAME: &str = "bed-01";

fn new(store: Store) -> Ward {
    Ward::new(
        store,
        2,
        StateConfig {
            t_min_cleaning_ms: 50,
            t_discharge_alert_ms: 100,
        },
        0,
    )
    .unwrap()
}
fn ward() -> Ward {
    new(Store::open(Path::new(":memory:")).unwrap())
}

fn send(w: &mut Ward, kind: &str, now: u64, payload: &Value) -> Option<u64> {
    w.ingest(NAME, kind, &serde_json::to_vec(payload).unwrap(), now)
        .unwrap()
}
fn sample(w: &mut Ward, ts: u64, occupied: bool) {
    let seq = w.beds[NAME].seq;
    send(
        w,
        "telemetry",
        ts,
        &json!({"ts":ts,"seq":seq,"score":if occupied {0.8} else {0.0},"occupied":occupied,"vacancy_confirmed":!occupied}),
    );
}
fn badge(w: &mut Ward, seq: u64, ts: u64, now: u64) {
    assert_eq!(
        send(w, "badge", now, &json!({"seq":seq,"ts":ts,"badge_id":7})),
        Some(seq)
    );
}

#[test]
fn replay_after_restart_is_acknowledged_without_applying_twice() {
    let mut w = ward();
    sample(&mut w, 1, false);
    let occupied = json!({"seq":1,"ts":2,"occupied":true});
    assert_eq!(send(&mut w, "occupancy", 2, &occupied), Some(1));
    assert!(w.command(NAME, 3, "discharge").unwrap().is_some());
    let mut w = new(w.store);
    assert_eq!(send(&mut w, "occupancy", 4, &occupied), Some(1));
    assert_eq!(w.beds[NAME].bed.state, BedState::CleaningPending);
    assert_eq!(w.beds[NAME].bed.observation, Observation::Unknown);
    assert_eq!(w.store.history(Some(NAME), 1).unwrap()[0].kind, "replay");
    assert_eq!(w.beds["bed-02"].seq, 0);
}

#[test]
fn stale_badge_cannot_finish_after_new_telemetry() {
    let mut w = ward();
    sample(&mut w, 1, true);
    w.command(NAME, 2, "discharge").unwrap();
    badge(&mut w, 1, 3, 3);
    w.disconnect();
    sample(&mut w, 100, false);
    badge(&mut w, 2, 99, 101);
    assert!(matches!(w.beds[NAME].bed.state, BedState::Cleaning { .. }));
    assert_eq!(
        w.store.history(None, 1).unwrap()[0].data["result"],
        "refused"
    );
    badge(&mut w, 3, 102, 102);
    assert_eq!(w.beds[NAME].bed.state, BedState::Available);
    let record = &w.store.history(None, 1).unwrap()[0];
    assert_eq!(record.data["duration_ms"], 99);
    assert!(record.data.get("badge_id").is_none());
}

#[test]
fn stale_or_missing_score_invalidates_known_vacancy() {
    let mut w = ward();
    sample(&mut w, 10, false);
    w.tick(4011).unwrap();
    assert_eq!(w.beds[NAME].bed.observation, Observation::Unknown);
    send(
        &mut w,
        "telemetry",
        5000,
        &json!({"ts":10,"seq":0,"score":0.0,"occupied":false}),
    );
    assert_eq!(w.beds[NAME].bed.observation, Observation::Unknown);
    sample(&mut w, 6000, false);
    send(
        &mut w,
        "telemetry",
        6001,
        &json!({"ts":6001,"seq":0,"score":null,"occupied":false}),
    );
    assert_eq!(w.beds[NAME].bed.observation, Observation::Unknown);
}

#[test]
fn reset_keeps_sequence_watermark_and_history() {
    let mut w = ward();
    sample(&mut w, 1, true);
    w.demo(
        2,
        json!({"action":"reset"}),
        &json!({"sequences":{"bed-01":5}}),
    )
    .unwrap();
    let mut w = new(w.store);
    let old = json!({"seq":5,"ts":1,"occupied":true});
    assert_eq!(send(&mut w, "occupancy", 3, &old), Some(5));
    assert_eq!(w.beds[NAME].bed.state, BedState::Available);
    assert_eq!(w.store.verify().unwrap(), 3);
}

#[test]
fn tick_emits_only_one_alert_even_across_restart() {
    let mut w = ward();
    sample(&mut w, 1, true);
    sample(&mut w, 2, false);
    w.tick(102).unwrap();
    let mut w = new(w.store);
    w.tick(103).unwrap();
    let log = w.store.history(None, 10).unwrap();
    assert_eq!(log.iter().filter(|e| e.kind == "tick").count(), 1);
    assert_eq!(log[0].data["alerts"][0], "PossibleUnregisteredDischarge");
}

#[test]
fn historical_occupancy_does_not_overwrite_newer_cancellation() {
    let mut w = ward();
    w.command(NAME, 100, "reserve").unwrap();
    w.command(NAME, 200, "cancel").unwrap();
    send(
        &mut w,
        "occupancy",
        201,
        &json!({"ts":150,"seq":1,"occupied":true}),
    );
    assert_eq!(w.beds[NAME].bed.state, BedState::Available);
    assert_eq!(w.beds[NAME].seq, 1);
    sample(&mut w, 300, true);
    assert_eq!(w.beds[NAME].bed.state, BedState::Occupied);
}

#[test]
fn unconfirmed_vacancy_cannot_end_cleaning() {
    let mut w = ward();
    sample(&mut w, 1, true);
    w.command(NAME, 2, "discharge").unwrap();
    badge(&mut w, 1, 3, 3);
    send(
        &mut w,
        "telemetry",
        90,
        &json!({"ts":90,"seq":1,"score":0.9,"occupied":false,"vacancy_confirmed":false}),
    );
    badge(&mut w, 2, 95, 95);
    assert!(matches!(w.beds[NAME].bed.state, BedState::Cleaning { .. }));
    assert_eq!(w.beds[NAME].bed.observation, Observation::Unknown);
}

#[test]
fn reset_hides_previous_cleaning_without_erasing_audit() {
    let mut w = ward();
    sample(&mut w, 1, true);
    w.command(NAME, 2, "discharge").unwrap();
    badge(&mut w, 1, 3, 3);
    let log = w.store.cleaning(Some(NAME), None, 1).unwrap();
    let staff: u32 = serde_json::from_value(log[0].data["staff"].clone()).unwrap();
    assert_eq!(w.store.cleaning(None, Some(staff), 10).unwrap(), log);
    assert_eq!(
        w.store.cleaning(None, Some(staff ^ 1), 10).unwrap(),
        Vec::<Record>::new()
    );
    assert_eq!(
        w.store.cleaning(Some("bed-02"), None, 10).unwrap(),
        Vec::<Record>::new()
    );
    w.demo(
        4,
        json!({"action":"reset"}),
        &json!({"sequences":{"bed-01":1}}),
    )
    .unwrap();
    let w = new(w.store);
    assert_eq!(
        w.store.cleaning(None, None, 10).unwrap(),
        Vec::<Record>::new()
    );
    assert_eq!(w.store.history(Some(NAME), 1).unwrap(), log);
    assert_eq!(w.store.verify().unwrap(), 4);
}
