use crate::{CHANNELS, Health, HealthConfig, Millis, PRESSURE, RADAR, Sample};

#[derive(Clone, Copy, Debug)]
struct FlatWindow {
    since: Millis,
    min: u16,
    max: u16,
}

impl FlatWindow {
    fn new(now: Millis, raw: u16) -> Self {
        Self {
            since: now,
            min: raw,
            max: raw,
        }
    }

    fn update(&mut self, now: Millis, raw: u16, cfg: HealthConfig) -> bool {
        self.min = self.min.min(raw);
        self.max = self.max.max(raw);
        if self.max - self.min > cfg.stuck_epsilon {
            *self = Self::new(now, raw);
        }
        now - self.since >= cfg.stuck_window_ms
    }
}

#[derive(Debug)]
pub struct HealthMonitor {
    cfg: HealthConfig,
    flat: [Option<FlatWindow>; 4],
    disagreement: [Option<Millis>; CHANNELS],
    last: Option<Millis>,
}

impl HealthMonitor {
    #[must_use]
    pub fn new(cfg: HealthConfig) -> Self {
        Self {
            cfg,
            flat: [None; 4],
            disagreement: [None; CHANNELS],
            last: None,
        }
    }

    fn pressure_health(
        &mut self,
        i: usize,
        now: Millis,
        reading: Option<u16>,
        occupied: bool,
    ) -> Health {
        let window = &mut self.flat[i];
        if let Some(raw) = reading {
            if raw > self.cfg.adc_max {
                *window = None;
                return Health::OutOfRange;
            }
            if !occupied {
                *window = None;
            } else if window
                .get_or_insert_with(|| FlatWindow::new(now, raw))
                .update(now, raw, self.cfg)
            {
                return Health::Stuck;
            }
            Health::Ok
        } else {
            *window = None;
            Health::Missing
        }
    }

    /// Check disagreement against the same snapshot for all channels.
    pub fn update(
        &mut self,
        now: Millis,
        s: &Sample,
        votes: &[Option<f32>; CHANNELS],
        occupied: bool,
    ) -> [Health; CHANNELS] {
        if self.last.is_some_and(|last| now < last) {
            *self = Self::new(self.cfg);
        }
        self.last = Some(now);
        let mut health = [Health::Ok; CHANNELS];
        for i in PRESSURE {
            health[i] = self.pressure_health(i, now, s.pressure[i], occupied);
        }
        if s.radar.is_none() {
            health[RADAR] = Health::Missing;
        }

        let high =
            |i: usize| health[i] == Health::Ok && votes[i].is_some_and(|v| v >= self.cfg.vote_high);
        let mut disagrees = [false; CHANNELS];
        let has_peers = health.iter().filter(|&&h| h == Health::Ok).count() >= 2;
        if has_peers && !s.radar.is_some_and(|r| r.presence) {
            for i in PRESSURE {
                disagrees[i] = high(i)
                    && PRESSURE.iter().all(|&j| {
                        i == j
                            || health[j] != Health::Ok
                            || votes[j].is_some_and(|v| v <= self.cfg.vote_low)
                    });
            }
            disagrees[RADAR] =
                s.radar.is_some() && PRESSURE.iter().filter(|&&i| high(i)).count() >= 3;
        }

        for (i, since) in self.disagreement.iter_mut().enumerate() {
            if !disagrees[i] {
                *since = None;
            } else if now - *since.get_or_insert(now) >= self.cfg.disagree_ms {
                health[i] = Health::Disagree;
            }
        }
        health
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RadarReading;

    fn monitor() -> HealthMonitor {
        HealthMonitor::new(HealthConfig::default())
    }

    fn reading(raw: u16, presence: bool) -> Sample {
        Sample {
            pressure: [Some(raw); 4],
            radar: Some(RadarReading {
                presence,
                moving: false,
            }),
        }
    }

    #[test]
    fn missing_and_out_of_range() {
        let sample = Sample {
            pressure: [Some(4095), None, Some(5000), Some(80)],
            radar: None,
        };
        let health = monitor().update(0, &sample, &[Some(0.0); CHANNELS], false);
        assert_eq!(
            health,
            [
                Health::Ok,
                Health::Missing,
                Health::OutOfRange,
                Health::Ok,
                Health::Missing
            ]
        );
    }

    #[test]
    fn stuck_only_when_occupied_and_flat() {
        let mut m = monitor();
        let mut s = reading(1500, true);
        let votes = [Some(0.8); CHANNELS];
        m.update(0, &s, &votes, true);
        assert_eq!(m.update(59_900, &s, &votes, true)[0], Health::Ok);
        assert_eq!(m.update(60_000, &s, &votes, true)[0], Health::Stuck);
        s.pressure[0] = Some(1510);
        assert_eq!(m.update(61_000, &s, &votes, true)[0], Health::Ok);
        assert_eq!(m.update(130_000, &s, &votes, false)[0], Health::Ok);
        assert_eq!(m.update(200_000, &s, &votes, false)[0], Health::Ok);
        assert_eq!(m.update(200_100, &s, &votes, true)[0], Health::Ok);
    }

    #[test]
    fn breathing_signal_is_not_stuck() {
        let mut m = monitor();
        for t in (0..=120_000).step_by(100) {
            let s = reading(if t % 200 == 0 { 1540 } else { 1460 }, true);
            assert_eq!(
                m.update(t, &s, &[Some(0.8); CHANNELS], true),
                [Health::Ok; CHANNELS]
            );
        }
    }

    #[test]
    fn only_surviving_channel_has_no_consensus_to_disagree_with() {
        let mut m = monitor();
        let s = Sample {
            pressure: [Some(1830), None, None, None],
            radar: None,
        };
        let votes = [Some(1.0), None, None, None, None];
        m.update(0, &s, &votes, true);
        assert_eq!(m.update(30_000, &s, &votes, true)[0], Health::Ok);
    }

    #[test]
    fn phantom_pressure_disagrees_after_window() {
        let mut m = monitor();
        let mut s = reading(80, false);
        s.pressure[1] = Some(1655);
        let mut votes = [Some(0.0); CHANNELS];
        votes[1] = Some(0.9);
        m.update(0, &s, &votes, false);
        assert_eq!(m.update(29_900, &s, &votes, false)[1], Health::Ok);
        assert_eq!(m.update(30_000, &s, &votes, false)[1], Health::Disagree);
        s.radar.as_mut().unwrap().presence = true;
        assert_eq!(m.update(30_100, &s, &votes, false)[1], Health::Ok);
        s.radar.as_mut().unwrap().presence = false;
        m.update(30_200, &s, &votes, false);
        assert_eq!(m.update(60_100, &s, &votes, false)[1], Health::Ok);
    }

    #[test]
    fn side_lying_is_not_disagree() {
        let mut m = monitor();
        let votes = [Some(1.0), Some(0.1), Some(1.0), Some(0.1), Some(1.0)];
        for t in (0..=120_000).step_by(100) {
            let mut s = reading(1800, true);
            let delta = if t % 200 == 0 { 0 } else { 10 };
            s.pressure = [
                Some(1830 + delta),
                Some(255 + delta),
                Some(1830 + delta),
                Some(255 + delta),
            ];
            assert_eq!(m.update(t, &s, &votes, true), [Health::Ok; CHANNELS]);
        }
    }

    #[test]
    fn radar_disagrees_when_pressure_says_occupied() {
        let mut m = monitor();
        let s = reading(1830, false);
        let mut votes = [Some(1.0); CHANNELS];
        votes[RADAR] = Some(0.0);
        m.update(0, &s, &votes, true);
        assert_eq!(m.update(30_000, &s, &votes, true)[RADAR], Health::Disagree);
        let mut faulty = s;
        faulty.pressure[0] = Some(5000);
        faulty.pressure[1] = None;
        assert_eq!(m.update(30_100, &faulty, &votes, true)[RADAR], Health::Ok);
    }
}
