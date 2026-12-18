//! Synthetic ADC and radar signals. The load fractions are simulation assumptions.

use crate::scenario::Pose;
use giro_core::{Calibration, RadarReading, Sample};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand_distr::StandardNormal;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsConfig {
    pub empty_adc: u16,
    pub body_adc_total: f32,
    pub noise_sigma: f32,
    pub breathing_amp: f32,
    pub breathing_hz: f32,
    pub radar_miss_prob: f32,
    pub nurse_adc: u16,
    pub repositioning_period_s: f32,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            empty_adc: 80,
            body_adc_total: 7000.0,
            noise_sigma: 15.0,
            breathing_amp: 40.0,
            breathing_hz: 0.25,
            radar_miss_prob: 0.02,
            nurse_adc: 1500,
            repositioning_period_s: 2.0,
        }
    }
}

impl PhysicsConfig {
    #[must_use]
    pub fn calibration(&self) -> Calibration {
        let occupied = adc(f32::from(self.empty_adc) + self.body_adc_total * 0.25);
        Calibration {
            empty: [self.empty_adc; 4],
            occupied: [occupied; 4],
        }
    }
}

// Rounding and clamping guarantee a representable 12-bit result.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn adc(value: f32) -> u16 {
    value.round().clamp(0.0, 4095.0) as u16
}

fn load_fractions(pose: Pose, t_s: f32, period_s: f32) -> [f32; 4] {
    const LEFT: [f32; 4] = [0.50, 0.05, 0.40, 0.05];
    const RIGHT: [f32; 4] = [0.05, 0.50, 0.05, 0.40];
    const EDGE: [f32; 4] = [0.05, 0.40, 0.05, 0.50];
    match pose {
        Pose::Empty => [0.0; 4],
        Pose::LyingCenter => [0.30, 0.30, 0.20, 0.20],
        Pose::LyingLeft => LEFT,
        Pose::LyingRight => RIGHT,
        Pose::SittingEdge => EDGE,
        Pose::Repositioning => {
            let phase = t_s % (3.0 * period_s);
            let fractions = if phase < period_s {
                LEFT
            } else if phase < 2.0 * period_s {
                RIGHT
            } else {
                EDGE
            };
            if t_s % period_s < 0.5 {
                fractions.map(|fraction| fraction * 0.4)
            } else {
                fractions
            }
        }
    }
}

pub fn sample_at(
    t_s: f32,
    pose: Pose,
    nurse: bool,
    cfg: &PhysicsConfig,
    rng: &mut ChaCha8Rng,
) -> Sample {
    let occupied = pose != Pose::Empty;
    let respiration = if occupied {
        cfg.breathing_amp * (TAU * cfg.breathing_hz * t_s).sin()
    } else {
        0.0
    };
    let fractions = load_fractions(pose, t_s, cfg.repositioning_period_s);
    let pressure = std::array::from_fn(|i| {
        let noise: f32 = rng.sample(StandardNormal);
        let support = if nurse && i == 1 {
            f32::from(cfg.nurse_adc)
        } else {
            0.0
        };
        Some(adc(f32::from(cfg.empty_adc)
            + fractions[i] * cfg.body_adc_total
            + respiration
            + noise * cfg.noise_sigma
            + support))
    });
    let miss = rng.random::<f32>() < cfg.radar_miss_prob;
    let radar = Some(RadarReading {
        presence: (occupied && !miss) || nurse,
        moving: pose == Pose::Repositioning || nurse,
    });
    Sample { pressure, radar }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn same_seed_same_samples() {
        let mut a = ChaCha8Rng::seed_from_u64(42);
        let mut b = ChaCha8Rng::seed_from_u64(42);
        for step in 0_u16..1000 {
            let sample = |rng: &mut ChaCha8Rng| {
                sample_at(
                    f32::from(step) / 10.0,
                    Pose::Repositioning,
                    false,
                    &PhysicsConfig::default(),
                    rng,
                )
            };
            assert_eq!(sample(&mut a), sample(&mut b));
        }
    }

    #[test]
    fn lying_right_starves_channel_a() {
        let cfg = PhysicsConfig {
            noise_sigma: 0.0,
            breathing_amp: 0.0,
            ..PhysicsConfig::default()
        };
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let sample = sample_at(0.0, Pose::LyingRight, false, &cfg, &mut rng);
        assert_eq!(
            sample.pressure,
            [Some(430), Some(3580), Some(430), Some(2880)]
        );
        assert_eq!(cfg.calibration(), Calibration::default());
    }

    #[test]
    fn empty_bed_reads_near_empty_adc() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let total: u32 = (0..1000)
            .map(|_| {
                u32::from(
                    sample_at(0.0, Pose::Empty, false, &PhysicsConfig::default(), &mut rng)
                        .pressure[0]
                        .unwrap(),
                )
            })
            .sum();
        assert!((70_000..=90_000).contains(&total));
    }

    #[test]
    fn nurse_increases_only_b_and_activates_radar() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let cfg = PhysicsConfig {
            noise_sigma: 0.0,
            ..PhysicsConfig::default()
        };
        let sample = sample_at(0.0, Pose::Empty, true, &cfg, &mut rng);
        assert_eq!(sample.pressure, [Some(80), Some(1580), Some(80), Some(80)]);
        assert_eq!(
            sample.radar,
            Some(RadarReading {
                presence: true,
                moving: true
            })
        );
    }

    #[test]
    fn repositioning_drops_load_then_switches_sides() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let cfg = PhysicsConfig {
            noise_sigma: 0.0,
            breathing_amp: 0.0,
            ..PhysicsConfig::default()
        };
        let mut a = |t| sample_at(t, Pose::Repositioning, false, &cfg, &mut rng).pressure[0];
        assert_eq!(a(0.0), Some(1480));
        assert_eq!(a(0.5), Some(3580));
        assert_eq!(a(2.5), Some(430));
        assert_eq!(a(6.5), Some(3580));
    }
}
