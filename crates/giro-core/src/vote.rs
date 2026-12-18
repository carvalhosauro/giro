use crate::{CHANNELS, RadarReading};

/// Normalize a reading, falling back to a step above empty for invalid calibrations.
#[must_use]
pub fn pressure_vote(raw: u16, empty: u16, occupied: u16) -> f32 {
    if raw <= empty {
        0.0
    } else if raw >= occupied {
        1.0
    } else {
        f32::from(raw - empty) / f32::from(occupied - empty)
    }
}

#[must_use]
pub fn radar_vote(r: RadarReading) -> f32 {
    f32::from(r.presence)
}

/// Compute the weighted mean over usable readings only.
#[must_use]
pub fn fuse(votes: &[Option<f32>; CHANNELS], weights: &[f32; CHANNELS]) -> Option<f32> {
    let (mut weighted, mut total) = (0.0, 0.0);
    for (&vote, &weight) in votes.iter().zip(weights) {
        if let Some(value) = vote
            && value.is_finite()
            && weight.is_finite()
            && weight > 0.0
        {
            weighted += value * weight;
            total += weight;
        }
    }
    (total > 0.0 && total.is_finite() && weighted.is_finite()).then(|| weighted / total)
}

#[allow(clippy::float_cmp)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vote_is_linear_and_clamped() {
        assert_eq!(pressure_vote(80, 80, 1830), 0.0);
        assert_eq!(pressure_vote(1830, 80, 1830), 1.0);
        assert!((pressure_vote(955, 80, 1830) - 0.5).abs() < 1e-6);
        assert_eq!(pressure_vote(4000, 80, 1830), 1.0);
        assert_eq!(pressure_vote(0, 80, 1830), 0.0);
    }

    #[test]
    fn invalid_calibration_is_step_not_nan() {
        assert_eq!(pressure_vote(100, 500, 500), 0.0);
        assert_eq!(pressure_vote(600, 500, 500), 1.0);
        assert_eq!(pressure_vote(600, 900, 500), 0.0);
    }

    #[test]
    fn fuse_skips_missing_and_normalizes() {
        let w = [1.0, 1.0, 1.0, 1.0, 1.5];
        let v = [Some(1.0), None, Some(0.0), Some(1.0), Some(1.0)];
        assert!((fuse(&v, &w).unwrap() - 3.5 / 4.5).abs() < 1e-6);
    }

    #[test]
    fn fuse_none_when_nothing_usable() {
        assert_eq!(fuse(&[None; 5], &[1.0; 5]), None);
        assert_eq!(fuse(&[Some(1.0); 5], &[0.0; 5]), None);
    }
}
