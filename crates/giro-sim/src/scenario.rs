//! Versioned simulation inputs. Times are in seconds and spans are half-open.

use serde::{Deserialize, Serialize};
use std::{
    error::Error,
    fmt, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pose {
    Empty,
    LyingCenter,
    LyingLeft,
    LyingRight,
    SittingEdge,
    Repositioning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    A,
    B,
    C,
    D,
    Radar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultKind {
    Stuck,
    Zero,
    Noise,
    OutOfRange,
    Missing,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseAt {
    pub at_s: f32,
    pub pose: Pose,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultSpan {
    pub from_s: f32,
    pub to_s: Option<f32>,
    pub target: Target,
    pub kind: FaultKind,
}

impl FaultSpan {
    pub(crate) fn contains(self, time: f32) -> bool {
        self.from_s <= time && self.to_s.is_none_or(|end| time < end)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub from_s: f32,
    pub to_s: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    pub duration_s: u32,
    #[serde(default = "default_frequency")]
    pub sample_hz: u32,
    pub truth: Vec<PoseAt>,
    #[serde(default)]
    pub faults: Vec<FaultSpan>,
    #[serde(default)]
    pub nurse: Vec<Span>,
}

fn default_frequency() -> u32 {
    10
}

impl Scenario {
    #[must_use]
    pub fn pose_at(&self, t_s: f32) -> Pose {
        let count = self.truth.partition_point(|p| p.at_s <= t_s);
        self.truth[..count].last().map_or(Pose::Empty, |p| p.pose)
    }

    #[must_use]
    pub fn nurse_at(&self, t_s: f32) -> bool {
        self.nurse.iter().any(|s| (s.from_s..s.to_s).contains(&t_s))
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.name.trim().is_empty() || self.duration_s == 0 {
            return Err("name must be non-empty and duration_s must be positive");
        }
        if self.sample_hz == 0 || !1_000_u32.is_multiple_of(self.sample_hz) {
            return Err("sample_hz must be a positive divisor of 1000");
        }
        if self.truth.first().is_none_or(|p| p.at_s != 0.0) {
            return Err("truth must start at at_s = 0");
        }
        let duration = f64::from(self.duration_s);
        if self
            .truth
            .iter()
            .any(|p| !(0.0..duration).contains(&f64::from(p.at_s)))
            || self.truth.windows(2).any(|w| w[0].at_s >= w[1].at_s)
        {
            return Err("truth times must increase strictly within the scenario");
        }
        let valid_span = |start: f32, end: Option<f32>| {
            let end = end.map_or(duration, f64::from);
            start >= 0.0 && f64::from(start) < end && end <= duration
        };
        if self
            .nurse
            .iter()
            .any(|s| !valid_span(s.from_s, Some(s.to_s)))
        {
            return Err("nurse requires 0 <= from_s < to_s <= duration_s");
        }
        for (index, fault) in self.faults.iter().enumerate() {
            if !valid_span(fault.from_s, fault.to_s) {
                return Err("faults require 0 <= from_s < to_s <= duration_s");
            }
            if fault.target == Target::Radar && fault.kind == FaultKind::OutOfRange {
                return Err("out_of_range only applies to pressure channels");
            }
            if self.faults[..index].iter().any(|other| {
                other.target == fault.target
                    && (other.contains(fault.from_s) || fault.contains(other.from_s))
            }) {
                return Err("overlapping faults on the same target");
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct ScenarioError {
    path: PathBuf,
    reason: String,
}

impl ScenarioError {
    fn new(path: &Path, reason: impl fmt::Display) -> Self {
        Self {
            path: path.to_owned(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.reason)
    }
}

impl Error for ScenarioError {}

/// Read and validate a TOML scenario.
///
/// # Errors
/// Returns a path-qualified error on read, syntax or validation failure.
pub fn load(path: &Path) -> Result<Scenario, ScenarioError> {
    let text = fs::read_to_string(path).map_err(|e| ScenarioError::new(path, e))?;
    let scenario: Scenario = toml::from_str(&text).map_err(|e| ScenarioError::new(path, e))?;
    scenario
        .validate()
        .map_err(|e| ScenarioError::new(path, e))?;
    Ok(scenario)
}

/// Load the directory's TOML files in ascending filename order.
///
/// # Errors
/// Returns an error for an unreadable or empty library, invalid input or duplicate names.
pub fn load_dir(dir: &Path) -> Result<Vec<Scenario>, ScenarioError> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| ScenarioError::new(dir, e))? {
        let path = entry.map_err(|e| ScenarioError::new(dir, e))?.path();
        if path.extension().is_some_and(|ext| ext == "toml") {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        return Err(ScenarioError::new(dir, "no TOML scenarios found"));
    }
    paths.sort();
    let mut scenarios: Vec<Scenario> = Vec::with_capacity(paths.len());
    for path in paths {
        let scenario = load(&path)?;
        if scenarios.iter().any(|s| s.name == scenario.name) {
            return Err(ScenarioError::new(&path, "duplicate scenario name"));
        }
        scenarios.push(scenario);
    }
    Ok(scenarios)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pose_lookup_uses_last_entry_at_or_before() {
        let scenario: Scenario = toml::from_str(
            "name='test'\nduration_s=90\ntruth=[{at_s=0.0,pose='empty'}, {at_s=60.0,pose='lying_center'}]",
        ).unwrap();
        assert_eq!(scenario.pose_at(59.9), Pose::Empty);
        assert_eq!(scenario.pose_at(60.0), Pose::LyingCenter);
    }
}
