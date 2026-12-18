//! Sample-level classification and episode-level latency for a single detector.

use std::ops::AddAssign;

use crate::run::Frame;

pub const MATCH_WINDOW_MS: u64 = 60_000;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confusion {
    pub tp: u64,
    pub fp: u64,
    pub tn: u64,
    pub fn_: u64,
}

impl AddAssign for Confusion {
    fn add_assign(&mut self, other: Self) {
        self.tp += other.tp;
        self.fp += other.fp;
        self.tn += other.tn;
        self.fn_ += other.fn_;
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Simulated sample counts fit in 53 bits"
)]
fn ratio(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f64 / denominator as f64
    }
}

impl Confusion {
    #[must_use]
    pub fn accuracy(&self) -> f64 {
        ratio(self.tp + self.tn, self.tp + self.tn + self.fp + self.fn_)
    }

    #[must_use]
    pub fn precision(&self) -> f64 {
        ratio(self.tp, self.tp + self.fp)
    }

    #[must_use]
    pub fn recall(&self) -> f64 {
        ratio(self.tp, self.tp + self.fn_)
    }

    #[must_use]
    pub fn f1(&self) -> f64 {
        ratio(2 * self.tp, 2 * self.tp + self.fp + self.fn_)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Matched { truth_ms: u64, detected_ms: u64 },
    Missed { truth_ms: u64 },
    False { detected_ms: u64 },
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct EventStats {
    pub events: Vec<Event>,
}

impl EventStats {
    #[must_use]
    pub fn matched(&self) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(e, Event::Matched { .. }))
            .count()
    }

    #[must_use]
    pub fn missed(&self) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(e, Event::Missed { .. }))
            .count()
    }

    #[must_use]
    pub fn false_count(&self) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(e, Event::False { .. }))
            .count()
    }

    #[must_use]
    pub fn latencies_ms(&self) -> Vec<u64> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::Matched {
                    truth_ms,
                    detected_ms,
                } => Some(detected_ms - truth_ms),
                _ => None,
            })
            .collect()
    }

    fn record_detection(&mut self, detected_ms: u64, current_episode: bool) {
        // Each new episode starts with a provisional miss. Its first valid detection
        // replaces that record, so subsequent oscillations cannot reuse the pair.
        if current_episode
            && let Some(last) = self.events.last_mut()
            && let Event::Missed { truth_ms } = *last
            && detected_ms - truth_ms <= MATCH_WINDOW_MS
        {
            *last = Event::Matched {
                truth_ms,
                detected_ms,
            };
        } else {
            self.events.push(Event::False { detected_ms });
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct RunMetrics {
    pub confusion: Confusion,
    pub entries: EventStats,
    pub exits: EventStats,
}

impl RunMetrics {
    fn direction(&mut self, occupied: bool) -> &mut EventStats {
        if occupied {
            &mut self.entries
        } else {
            &mut self.exits
        }
    }
}

/// Score transitions in timestamp order. Both streams start vacant before frame zero.
///
/// # Panics
/// Panics if there is not exactly one detection per frame or timestamps go backwards.
#[must_use]
pub fn evaluate(frames: &[Frame], detected: &[bool]) -> RunMetrics {
    assert_eq!(
        frames.len(),
        detected.len(),
        "one detection per frame required"
    );
    let mut result = RunMetrics::default();
    let (mut previous_truth, mut previous_detection) = (false, false);
    let mut previous_ms = 0;
    for (frame, &occupied) in frames.iter().zip(detected) {
        assert!(
            frame.t_ms >= previous_ms,
            "frame timestamps must be ordered"
        );
        match (frame.truth, occupied) {
            (true, true) => result.confusion.tp += 1,
            (true, false) => result.confusion.fn_ += 1,
            (false, true) => result.confusion.fp += 1,
            (false, false) => result.confusion.tn += 1,
        }
        if frame.truth != previous_truth {
            result.direction(frame.truth).events.push(Event::Missed {
                truth_ms: frame.t_ms,
            });
        }
        if occupied != previous_detection {
            result
                .direction(occupied)
                .record_detection(frame.t_ms, occupied == frame.truth);
        }
        (previous_truth, previous_detection, previous_ms) = (frame.truth, occupied, frame.t_ms);
    }
    result
}

/// Nearest-rank percentile of sorted samples, using a fraction in [0, 1].
/// An empty sample or invalid fraction has no percentile.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The rank is rounded up and bounded by the in-memory event count"
)]
pub fn percentile(sorted: &[u64], p: f64) -> Option<u64> {
    if !(0.0..=1.0).contains(&p) {
        return None;
    }
    let rank = (sorted.len() as f64 * p).ceil() as usize;
    sorted.get(rank.saturating_sub(1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use giro_core::Sample;

    fn run(truth: &[bool], detected: &[bool]) -> RunMetrics {
        let frames: Vec<_> = (0_u64..)
            .zip(truth)
            .map(|(i, &truth)| Frame {
                t_ms: i * 100,
                truth,
                sample: Sample::default(),
            })
            .collect();
        evaluate(&frames, detected)
    }

    #[test]
    fn perfect_detector() {
        let truth = [true, true, false, false, true];
        let result = run(&truth, &truth);
        assert_eq!(
            result.confusion,
            Confusion {
                tp: 3,
                tn: 2,
                ..Confusion::default()
            }
        );
        assert_eq!(result.entries.latencies_ms(), [0, 0]);
        assert_eq!(result.exits.latencies_ms(), [0]);
        assert_eq!(result.entries.false_count() + result.exits.false_count(), 0);
    }

    #[test]
    fn delayed_entry_latency() {
        let mut truth = [false; 70];
        let mut detected = [false; 70];
        truth[10..].fill(true);
        detected[60..].fill(true);
        let result = run(&truth, &detected);
        assert_eq!(result.confusion.fn_, 50);
        assert_eq!(result.entries.latencies_ms(), [5_000]);
    }

    #[test]
    fn flapping_counts_false_transitions() {
        let detected: [bool; 70] = std::array::from_fn(|i| (i / 10) % 2 == 0);
        let result = run(&[true; 70], &detected);
        assert_eq!(result.entries.matched(), 1);
        assert_eq!(result.entries.false_count(), 3);
        assert_eq!(result.exits.false_count(), 3);
    }

    #[test]
    fn matches_only_current_episode() {
        let mut truth = [true; 251];
        truth[100..200].fill(false);
        let mut detected = [false; 251];
        detected[250] = true;
        let result = run(&truth, &detected);
        assert_eq!(
            result.entries.events,
            [
                Event::Missed { truth_ms: 0 },
                Event::Matched {
                    truth_ms: 20_000,
                    detected_ms: 25_000
                },
            ]
        );
        assert_eq!(result.exits.events, [Event::Missed { truth_ms: 10_000 }]);
        assert_eq!(result.entries.latencies_ms(), [5_000]);
    }

    #[test]
    fn detection_at_next_episode_is_false() {
        let result = run(&[true, false], &[false, true]);
        assert_eq!(result.entries.missed(), 1);
        assert_eq!(result.entries.false_count(), 1);
        assert_eq!(result.exits.missed(), 1);
    }

    #[test]
    fn match_window_boundary() {
        let truth = [true; 602];
        let mut detected = [false; 602];
        detected[600..].fill(true);
        assert_eq!(run(&truth, &detected).entries.latencies_ms(), [60_000]);
        detected[600] = false;
        let late = run(&truth, &detected);
        assert_eq!(
            late.entries.events,
            [
                Event::Missed { truth_ms: 0 },
                Event::False {
                    detected_ms: 60_100
                },
            ]
        );
        assert_eq!(late.entries.latencies_ms(), []);
    }

    #[test]
    fn ratios_use_aggregated_counts_and_handle_empty_inputs() {
        let mut confusion = run(&[], &[]).confusion;
        for ratio in [
            confusion.precision(),
            confusion.recall(),
            confusion.accuracy(),
            confusion.f1(),
        ] {
            assert!(ratio.abs() < f64::EPSILON);
        }
        confusion += run(&[true, false, true], &[true, true, false]).confusion;
        confusion += run(&[false, true], &[false, false]).confusion;
        assert!((confusion.accuracy() - 0.4).abs() < f64::EPSILON);
        assert!((confusion.precision() - 0.5).abs() < f64::EPSILON);
        assert!((confusion.recall() - 1.0 / 3.0).abs() < f64::EPSILON);
        assert!((confusion.f1() - 0.4).abs() < f64::EPSILON);
    }

    #[test]
    fn percentile_nearest_rank() {
        let samples = [10, 20, 30, 40];
        assert_eq!(percentile(&samples, 0.0), Some(10));
        assert_eq!(percentile(&samples, 0.50), Some(20));
        assert_eq!(percentile(&samples, 0.95), Some(40));
        assert_eq!(percentile(&samples, 1.0), Some(40));
        assert_eq!(percentile(&[], 0.95), None);
        assert_eq!(percentile(&samples, f64::NAN), None);
    }
}
