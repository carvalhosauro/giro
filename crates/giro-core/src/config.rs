use crate::{CHANNELS, Millis};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calibration {
    pub empty: [u16; 4],
    pub occupied: [u16; 4],
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            empty: [80; 4],
            occupied: [1830; 4],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntegratorConfig {
    pub theta_on: f32,
    pub theta_off: f32,
    pub t_on_ms: Millis,
    pub t_off_ms: Millis,
    pub max_dt_ms: Millis,
}

impl Default for IntegratorConfig {
    fn default() -> Self {
        Self {
            theta_on: 0.6,
            theta_off: 0.3,
            t_on_ms: 5_000,
            t_off_ms: 30_000,
            max_dt_ms: 1_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthConfig {
    pub adc_max: u16,
    pub stuck_window_ms: Millis,
    pub stuck_epsilon: u16,
    pub disagree_ms: Millis,
    pub vote_high: f32,
    pub vote_low: f32,
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            adc_max: 4095,
            stuck_window_ms: 60_000,
            stuck_epsilon: 3,
            disagree_ms: 30_000,
            vote_high: 0.6,
            vote_low: 0.3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeConfig {
    pub weights: [f32; CHANNELS],
    pub integrator: IntegratorConfig,
    pub health: HealthConfig,
    pub calibration: Calibration,
}

impl Default for NodeConfig {
    fn default() -> Self {
        Self {
            weights: [1.0, 1.0, 1.0, 1.0, 1.5],
            integrator: IntegratorConfig::default(),
            health: HealthConfig::default(),
            calibration: Calibration::default(),
        }
    }
}

#[allow(clippy::float_cmp)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let c = NodeConfig::default();
        assert_eq!(c.weights, [1.0, 1.0, 1.0, 1.0, 1.5]);
        assert_eq!(c.integrator.theta_on, 0.6);
        assert_eq!(c.integrator.theta_off, 0.3);
        assert_eq!(c.integrator.t_on_ms, 5_000);
        assert_eq!(c.integrator.t_off_ms, 30_000);
        assert_eq!(c.integrator.max_dt_ms, 1_000);
        assert_eq!(c.health.adc_max, 4095);
        assert_eq!((c.health.vote_high, c.health.vote_low), (0.6, 0.3));
        assert_eq!(
            (c.health.stuck_window_ms, c.health.stuck_epsilon),
            (60_000, 3)
        );
        assert_eq!(c.health.disagree_ms, 30_000);
    }
}
