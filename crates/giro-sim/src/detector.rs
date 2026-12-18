//! Replay adapters for the four hypothetical FSR positions and the edge node.

use giro_core::{EdgeNode, Millis, Sample};

pub trait Detector {
    fn name(&self) -> &'static str;
    fn step(&mut self, now: Millis, sample: &Sample) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum V1Threshold {
    A,
    B,
    C,
    D,
}

impl Detector for V1Threshold {
    fn name(&self) -> &'static str {
        match self {
            Self::A => "v1-a",
            Self::B => "v1-b",
            Self::C => "v1-c",
            Self::D => "v1-d",
        }
    }

    fn step(&mut self, _now: Millis, sample: &Sample) -> bool {
        sample.pressure[*self as usize].is_some_and(|value| value > 500)
    }
}

pub struct V2Fusion(pub EdgeNode);

impl Detector for V2Fusion {
    fn name(&self) -> &'static str {
        "v2"
    }

    fn step(&mut self, now: Millis, sample: &Sample) -> bool {
        self.0.step(now, sample).occupied
    }
}
