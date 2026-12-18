#![no_std]
//! Deterministic occupancy inference for the simulator and the embedded node.

mod config;
mod health;
mod integrator;
mod node;
mod sample;
mod vote;

pub use config::{Calibration, HealthConfig, IntegratorConfig, NodeConfig};
pub use health::HealthMonitor;
pub use integrator::Integrator;
pub use node::{EdgeNode, NodeOutput};
pub use sample::{Health, RadarReading, Sample};
pub use vote::{fuse, pressure_vote, radar_vote};

pub type Millis = u64;
pub const CHANNELS: usize = 5;
pub const PRESSURE: [usize; 4] = [0, 1, 2, 3];
pub const RADAR: usize = 4;
