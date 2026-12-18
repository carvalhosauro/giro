#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RadarReading {
    pub presence: bool,
    pub moving: bool,
}

/// One synchronized frame. A missing reading is distinct from an observed zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Sample {
    pub pressure: [Option<u16>; 4],
    pub radar: Option<RadarReading>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ok,
    Stuck,
    OutOfRange,
    Disagree,
    Missing,
}
