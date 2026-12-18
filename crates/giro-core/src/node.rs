use crate::{
    CHANNELS, Calibration, Health, HealthMonitor, Integrator, Millis, NodeConfig, PRESSURE, RADAR,
    Sample, fuse, pressure_vote, radar_vote,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeOutput {
    pub occupied: bool,
    pub changed: bool,
    pub score: Option<f32>,
    pub evidence_ms: Millis,
    pub health: [Health; CHANNELS],
    pub degraded: bool,
}

#[derive(Debug)]
pub struct EdgeNode {
    calibration: Calibration,
    weights: [f32; CHANNELS],
    integrator: Integrator,
    health: HealthMonitor,
}

impl EdgeNode {
    #[must_use]
    pub fn new(cfg: NodeConfig) -> Self {
        Self {
            calibration: cfg.calibration,
            weights: cfg.weights,
            integrator: Integrator::new(cfg.integrator),
            health: HealthMonitor::new(cfg.health),
        }
    }

    /// Process one frame at an externally supplied timestamp in milliseconds.
    pub fn step(&mut self, now: Millis, s: &Sample) -> NodeOutput {
        let previous = self.integrator.occupied();
        let mut votes = [None; CHANNELS];
        for i in PRESSURE {
            votes[i] = s.pressure[i].map(|raw| {
                pressure_vote(raw, self.calibration.empty[i], self.calibration.occupied[i])
            });
        }
        votes[RADAR] = s.radar.map(radar_vote);
        let health = self.health.update(now, s, &votes, previous);
        for (vote, status) in votes.iter_mut().zip(health) {
            if status != Health::Ok {
                *vote = None;
            }
        }

        let score = fuse(&votes, &self.weights);
        if let Some(value) = score {
            self.integrator.step(now, value);
        } else {
            self.integrator.interrupt();
        }
        let occupied = self.integrator.occupied();
        // With a single radar, any two healthy channels include a pressure sensor.
        let healthy = health.iter().filter(|&&h| h == Health::Ok).count();
        NodeOutput {
            occupied,
            changed: previous != occupied,
            score,
            evidence_ms: self.integrator.evidence_ms(),
            health,
            degraded: score.is_none() || healthy < 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RadarReading;

    fn sample(raw: u16, presence: bool) -> Sample {
        Sample {
            pressure: [Some(raw); 4],
            radar: Some(RadarReading {
                presence,
                moving: false,
            }),
        }
    }

    fn occupied_node() -> EdgeNode {
        let mut node = EdgeNode::new(NodeConfig::default());
        for now in (0..=5_000).step_by(100) {
            let output = node.step(now, &sample(1830, true));
            assert_eq!(output.occupied, now == 5000);
            assert_eq!(output.changed, now == 5000);
        }
        node
    }

    #[test]
    fn lying_patient_detected_within_t_on() {
        let mut node = occupied_node();
        assert!(!node.step(5100, &sample(1830, true)).changed);
    }

    #[test]
    fn single_failed_channel_does_not_change_outcome() {
        for i in PRESSURE {
            for failure in [Some(0), None, Some(5000)] {
                let mut node = EdgeNode::new(NodeConfig::default());
                let mut s = sample(1830, true);
                s.pressure[i] = failure;
                for now in (0..=5100).step_by(100) {
                    let output = node.step(now, &s);
                    assert_eq!(output.occupied, now >= 5000);
                    assert_eq!(output.changed, now == 5000);
                    assert!(!output.degraded);
                }
            }
        }
    }

    #[test]
    fn all_channels_missing_holds_state_and_degrades() {
        let mut node = occupied_node();
        for now in (5100..=125_000).step_by(100) {
            let out = node.step(now, &Sample::default());
            assert!(out.occupied && out.degraded && !out.changed);
            assert_eq!(out.score, None);
        }
    }

    #[test]
    fn missing_data_breaks_absence() {
        for explicit_missing in [true, false] {
            let mut node = occupied_node();
            let empty = sample(80, false);
            for now in (5100..=25_100).step_by(100) {
                assert!(node.step(now, &empty).occupied);
            }
            if explicit_missing {
                for now in (25_200..145_200).step_by(100) {
                    node.step(now, &Sample::default());
                }
            }
            for now in (145_200..175_200).step_by(100) {
                assert!(node.step(now, &empty).occupied);
            }
            let out = node.step(175_200, &empty);
            assert!(!out.occupied && out.changed);
        }
    }

    #[test]
    fn nurse_leaning_on_empty_bed_does_not_enter() {
        let mut node = EdgeNode::new(NodeConfig::default());
        let mut s = sample(80, true);
        s.pressure[1] = Some(1580);
        for now in (0..=120_000).step_by(100) {
            assert!(!node.step(now, &s).occupied);
        }
    }

    #[test]
    fn redundancy_requires_two_healthy_channels_and_a_score() {
        let mut node = EdgeNode::new(NodeConfig::default());
        let mut s = sample(80, false);
        s.pressure = [None; 4];
        assert!(node.step(0, &s).degraded);
        s.pressure[0] = Some(80);
        assert!(!node.step(100, &s).degraded);
        s.radar = None;
        assert!(node.step(200, &s).degraded);
        s.pressure[1] = Some(80);
        assert!(!node.step(300, &s).degraded);
        let cfg = NodeConfig {
            weights: [0.0; CHANNELS],
            ..NodeConfig::default()
        };
        let out = EdgeNode::new(cfg).step(0, &sample(1830, true));
        assert_eq!(out.score, None);
        assert!(out.degraded);
    }
}
