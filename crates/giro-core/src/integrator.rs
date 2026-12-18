use crate::{IntegratorConfig, Millis};

/// Evidence accumulates for entry. Exit requires a continuous absence window.
#[derive(Debug)]
pub struct Integrator {
    cfg: IntegratorConfig,
    occupied: bool,
    evidence_ms: Millis,
    last: Option<Millis>,
    last_positive: bool,
    absence_since: Option<Millis>,
}

impl Integrator {
    #[must_use]
    pub fn new(cfg: IntegratorConfig) -> Self {
        Self {
            cfg,
            occupied: false,
            evidence_ms: 0,
            last: None,
            last_positive: false,
            absence_since: None,
        }
    }

    #[must_use]
    pub fn occupied(&self) -> bool {
        self.occupied
    }

    #[must_use]
    pub fn evidence_ms(&self) -> Millis {
        self.evidence_ms
    }

    /// Keep the decision during missing data, but discard evidence of continuous absence.
    pub fn interrupt(&mut self) {
        self.last = None;
        self.last_positive = false;
        if self.occupied {
            self.evidence_ms = 0;
            self.absence_since = None;
        }
    }

    pub fn step(&mut self, now: Millis, score: f32) -> bool {
        let last = self.last.replace(now).unwrap_or(now);
        let elapsed = now.saturating_sub(last);
        if self.occupied {
            if now < last || elapsed > self.cfg.max_dt_ms {
                self.absence_since = None;
            }
            if score <= self.cfg.theta_off {
                self.evidence_ms = now - *self.absence_since.get_or_insert(now);
                if self.evidence_ms >= self.cfg.t_off_ms {
                    self.occupied = false;
                    self.absence_since = None;
                    self.evidence_ms = 0;
                }
            } else {
                self.absence_since = None;
                self.evidence_ms = 0;
            }
        } else {
            let dt = elapsed.min(self.cfg.max_dt_ms);
            // Credit an interval only if both endpoints indicate presence.
            if self.last_positive && score >= self.cfg.theta_on {
                self.evidence_ms = self.evidence_ms.saturating_add(dt);
                if self.evidence_ms >= self.cfg.t_on_ms {
                    self.occupied = true;
                    self.evidence_ms = 0;
                }
            } else if score <= self.cfg.theta_off {
                self.evidence_ms = self.evidence_ms.saturating_sub(dt);
            }
        }
        self.last_positive = score >= self.cfg.theta_on;
        self.occupied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(i: &mut Integrator, from: Millis, to: Millis, step: usize, score: f32) -> bool {
        for now in (from..=to).step_by(step) {
            i.step(now, score);
        }
        i.occupied()
    }

    fn occupied_integrator() -> Integrator {
        let mut i = Integrator::new(IntegratorConfig::default());
        assert!(feed(&mut i, 0, 5000, 100, 0.9));
        i
    }

    #[test]
    fn every_short_trace_respects_minimum_dwell_times() {
        // Exhaust all sequences of low, intermediate, high and missing readings.
        let cfg = IntegratorConfig {
            t_on_ms: 200,
            t_off_ms: 300,
            ..IntegratorConfig::default()
        };
        for mut trace in 0_u32..4_u32.pow(8) {
            let mut i = Integrator::new(cfg);
            let mut changed_at = 0;
            for now in (0..800).step_by(100) {
                let before = i.occupied();
                match trace % 4 {
                    0 => {
                        i.step(now, cfg.theta_off);
                    }
                    1 => {
                        i.step(now, 0.45);
                    }
                    2 => {
                        i.step(now, cfg.theta_on);
                    }
                    _ => i.interrupt(),
                }
                trace /= 4;
                if before != i.occupied() {
                    let minimum = if before { cfg.t_off_ms } else { cfg.t_on_ms };
                    assert!(now - changed_at >= minimum);
                    changed_at = now;
                }
            }
        }
    }

    #[test]
    fn clock_reset_cancels_absence() {
        let mut i = occupied_integrator();
        feed(&mut i, 5100, 25_000, 100, 0.1);
        assert!(i.step(0, 0.1));
        assert_eq!(i.evidence_ms(), 0);
        assert!(feed(&mut i, 100, 29_900, 100, 0.1));
        assert!(!i.step(30_000, 0.1));
    }

    #[test]
    fn interrupted_presence_holds_without_adding_time() {
        let mut i = Integrator::new(IntegratorConfig::default());
        feed(&mut i, 0, 3000, 100, 0.6);
        i.interrupt();
        assert!(!i.step(30_000, 0.8));
        assert!(!i.step(30_100, 0.45));
        assert!(!i.step(30_100, 0.8));
        assert_eq!(i.evidence_ms(), 3000);
    }

    #[test]
    fn entry_does_not_count_time_before_first_positive_sample() {
        let mut i = Integrator::new(IntegratorConfig::default());
        assert!(!feed(&mut i, 0, 900, 100, 0.1));
        assert!(!feed(&mut i, 1000, 5900, 100, 0.9));
        assert_eq!(i.evidence_ms(), 4900);
        assert!(i.step(6000, 0.9));
    }

    #[test]
    fn enters_exactly_at_t_on() {
        let mut i = Integrator::new(IntegratorConfig::default());
        assert!(!feed(&mut i, 0, 4_900, 100, 0.9));
        assert!(i.step(5_000, 0.9));
    }

    #[test]
    fn exits_only_after_continuous_t_off() {
        let mut i = occupied_integrator();
        assert!(feed(&mut i, 5_100, 25_000, 100, 0.1));
        assert!(i.step(25_100, 0.9));
        assert!(feed(&mut i, 25_200, 45_000, 100, 0.1));
        assert!(!feed(&mut i, 45_100, 56_000, 100, 0.1));
    }

    #[test]
    fn presence_evidence_decays() {
        let mut i = Integrator::new(IntegratorConfig::default());
        feed(&mut i, 0, 3_000, 100, 0.9);
        feed(&mut i, 3_100, 6_000, 100, 0.1);
        assert!(!feed(&mut i, 6_100, 9_000, 100, 0.9));
    }

    #[test]
    fn middle_zone_breaks_continuous_absence() {
        let mut i = occupied_integrator();
        assert!(feed(&mut i, 5_100, 25_000, 100, 0.1));
        assert!(i.step(25_100, 0.45));
        assert!(feed(&mut i, 25_200, 55_100, 100, 0.1));
        assert!(!i.step(55_200, 0.1));
    }

    #[test]
    fn large_gap_is_capped() {
        let mut i = Integrator::new(IntegratorConfig::default());
        i.step(0, 0.9);
        assert!(!i.step(60_000, 0.9));
        assert_eq!(i.evidence_ms(), 1_000);
    }

    #[test]
    fn time_going_backwards_is_zero_dt() {
        let mut i = Integrator::new(IntegratorConfig::default());
        i.step(10_000, 0.9);
        i.step(5_000, 0.9);
        assert_eq!(i.evidence_ms(), 0);
    }
}
