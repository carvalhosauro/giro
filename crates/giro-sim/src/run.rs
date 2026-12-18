//! Generate one trace and replay it against independent detectors.

use crate::{
    detector::Detector,
    faults::FaultState,
    physics::{PhysicsConfig, sample_at},
    scenario::{Pose, Scenario},
};
use giro_core::{Millis, Sample};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub t_ms: Millis,
    pub truth: bool,
    pub sample: Sample,
}

/// Generate a validated scenario's trace over the half-open time range [0, duration).
#[must_use]
pub fn generate(sc: &Scenario, seed: u64, phys: &PhysicsConfig) -> Vec<Frame> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut faults = FaultState::new();
    let hz = u64::from(sc.sample_hz);
    let count = u64::from(sc.duration_s) * hz;
    (0..count)
        .map(|index| {
            let t_ms = index * 1_000 / hz;
            let seconds = Duration::from_millis(t_ms).as_secs_f32();
            let pose = sc.pose_at(seconds);
            let reading = sample_at(seconds, pose, sc.nurse_at(seconds), phys, &mut rng);
            Frame {
                t_ms,
                truth: pose != Pose::Empty,
                sample: faults.apply(seconds, &sc.faults, reading, &mut rng),
            }
        })
        .collect()
}

pub fn detect(frames: &[Frame], detector: &mut dyn Detector) -> Vec<bool> {
    frames
        .iter()
        .map(|f| detector.step(f.t_ms, &f.sample))
        .collect()
}
