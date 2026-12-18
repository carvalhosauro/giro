//! Sensitivity analysis, independent of the published baseline parameters.
use crate::{
    detector::V2Fusion,
    metrics::{EventStats, RunMetrics, evaluate, percentile},
    physics::PhysicsConfig,
    run::{Frame, detect, generate},
    scenario::Scenario,
};
use giro_core::{EdgeNode, NodeConfig};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct SweepRow {
    pub t_on_ms: u64,
    pub t_off_ms: u64,
    pub accuracy: String,
    pub f1: String,
    pub false_transitions: usize,
    pub entry_p50_ms: Option<u64>,
    pub exit_p50_ms: Option<u64>,
}

fn median(stats: &EventStats) -> Option<u64> {
    let mut times = stats.latencies_ms();
    times.sort_unstable();
    percentile(&times, 0.5)
}

/// All settings see the same trace. Keep only event records and confusion counts
/// across simulations, dropping the raw frames at the end of each run.
pub struct Sweep {
    cells: Vec<(NodeConfig, RunMetrics)>,
}

impl Sweep {
    #[must_use]
    pub fn new(t_on: &[u64], t_off: &[u64]) -> Self {
        let mut cells = Vec::new();
        for &on in t_on {
            for &off in t_off {
                let mut config = NodeConfig::default();
                config.integrator.t_on_ms = on;
                config.integrator.t_off_ms = off;
                cells.push((config, RunMetrics::default()));
            }
        }
        Self { cells }
    }

    pub fn add_trace(&mut self, frames: &[Frame]) {
        for (config, totals) in &mut self.cells {
            let detected = detect(frames, &mut V2Fusion(EdgeNode::new(*config)));
            let run = evaluate(frames, &detected);
            totals.confusion += run.confusion;
            totals.entries.events.extend(run.entries.events);
            totals.exits.events.extend(run.exits.events);
        }
    }

    #[must_use]
    pub fn rows(self) -> Vec<SweepRow> {
        self.cells
            .into_iter()
            .map(|(config, metrics)| SweepRow {
                t_on_ms: config.integrator.t_on_ms,
                t_off_ms: config.integrator.t_off_ms,
                accuracy: format!("{:.4}", metrics.confusion.accuracy()),
                f1: format!("{:.4}", metrics.confusion.f1()),
                false_transitions: metrics.entries.false_count() + metrics.exits.false_count(),
                entry_p50_ms: median(&metrics.entries),
                exit_p50_ms: median(&metrics.exits),
            })
            .collect()
    }
}

#[must_use]
pub fn sweep(scenarios: &[Scenario], seeds: u64, t_on: &[u64], t_off: &[u64]) -> Vec<SweepRow> {
    let mut grid = Sweep::new(t_on, t_off);
    for scenario in scenarios {
        for seed in 0..seeds {
            grid.add_trace(&generate(scenario, seed, &PhysicsConfig::default()));
        }
    }
    grid.rows()
}
