//! Fault injection after sampling. Each target can have one active fault at a time.

use crate::{
    physics::adc,
    scenario::{FaultKind, FaultSpan, Target},
};
use giro_core::{RadarReading, Sample};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand_distr::StandardNormal;

#[derive(Default)]
pub struct FaultState {
    pressure: [Option<(u32, Option<u16>)>; 4],
    radar: Option<(u32, Option<RadarReading>)>,
}

// The start time identifies a fault even when two stuck intervals touch.
fn freeze<T: Copy>(
    slot: &mut Option<(u32, Option<T>)>,
    start: f32,
    reading: Option<T>,
) -> Option<T> {
    if let Some((id, saved)) = *slot
        && id == start.to_bits()
    {
        return saved;
    }
    *slot = Some((start.to_bits(), reading));
    reading
}

impl FaultState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pass the scenario's faults in file order for each successive sample.
    pub fn apply(
        &mut self,
        t_s: f32,
        active: &[FaultSpan],
        mut sample: Sample,
        rng: &mut ChaCha8Rng,
    ) -> Sample {
        for fault in active.iter().filter(|f| f.contains(t_s)) {
            if fault.target == Target::Radar {
                sample.radar = match fault.kind {
                    FaultKind::Stuck => freeze(&mut self.radar, fault.from_s, sample.radar),
                    FaultKind::Zero => Some(RadarReading {
                        presence: false,
                        moving: false,
                    }),
                    FaultKind::Noise => sample.radar.map(|r| RadarReading {
                        presence: rng.random(),
                        ..r
                    }),
                    FaultKind::Missing => None,
                    // Rejected by the scenario loader: radar has no numeric ADC.
                    FaultKind::OutOfRange => sample.radar,
                };
            } else {
                let index = fault.target as usize;
                let channel = &mut sample.pressure[index];
                *channel = match fault.kind {
                    FaultKind::Stuck => freeze(&mut self.pressure[index], fault.from_s, *channel),
                    FaultKind::Zero => Some(0),
                    FaultKind::Noise => channel.map(|value| {
                        let noise: f32 = rng.sample(StandardNormal);
                        adc(f32::from(value) + 600.0 * noise)
                    }),
                    FaultKind::OutOfRange => Some(u16::MAX),
                    FaultKind::Missing => None,
                };
            }
        }
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn sample(value: u16) -> Sample {
        Sample {
            pressure: [Some(value); 4],
            radar: Some(RadarReading {
                presence: true,
                moving: true,
            }),
        }
    }

    #[test]
    fn stuck_freezes_first_value() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut state = FaultState::new();
        let stuck = FaultSpan {
            target: Target::A,
            kind: FaultKind::Stuck,
            from_s: 10.0,
            to_s: Some(20.0),
        };
        let faults = [
            stuck,
            FaultSpan {
                from_s: 20.0,
                to_s: None,
                ..stuck
            },
        ];
        for step in 0_u16..30 {
            let observed = state.apply(f32::from(step), &faults, sample(step), &mut rng);
            assert_eq!(
                observed.pressure[0],
                Some(if step < 10 { step } else { step / 10 * 10 })
            );
            assert_eq!(observed.pressure[1], Some(step));
        }
    }

    #[test]
    fn missing_radar_is_none() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut state = FaultState::new();
        let faults = [FaultSpan {
            target: Target::Radar,
            kind: FaultKind::Missing,
            from_s: 0.0,
            to_s: Some(5.0),
        }];
        assert_eq!(state.apply(0.0, &faults, sample(100), &mut rng).radar, None);
        assert_eq!(
            state.apply(5.0, &faults, sample(100), &mut rng),
            sample(100)
        );
    }

    #[test]
    fn simultaneous_faults_are_independent() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut state = FaultState::new();
        let fault = |target, kind| FaultSpan {
            target,
            kind,
            from_s: 0.0,
            to_s: None,
        };
        let faults = [
            fault(Target::A, FaultKind::Missing),
            fault(Target::B, FaultKind::Zero),
            fault(Target::C, FaultKind::OutOfRange),
            fault(Target::Radar, FaultKind::Zero),
        ];
        let observed = state.apply(0.0, &faults, sample(100), &mut rng);
        assert_eq!(
            observed.pressure,
            [None, Some(0), Some(u16::MAX), Some(100)]
        );
        assert_eq!(
            observed.radar,
            Some(RadarReading {
                presence: false,
                moving: false
            })
        );
    }
}
