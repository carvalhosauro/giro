//! Pure bed lifecycle. The server supplies ordered, deduplicated inputs and
//! signals stale telemetry with [`Input::ObservationLost`].

use giro_core::Millis;

pub type StaffId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BedState {
    Available,
    Reserved,
    Occupied,
    OccupiedAbsent { since: Millis, alerted: bool },
    CleaningPending,
    Cleaning { started_at: Millis, staff: StaffId },
    Blocked,
}

/// Physical occupancy is independent of admission and cleaning commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observation {
    Unknown,
    Occupied,
    Vacant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Reserve,
    CancelReservation,
    OccupancyDetected,
    VacancyDetected,
    ObservationLost,
    Discharge,
    BadgeTap { staff: StaffId },
    Block,
    Unblock,
    Tick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    UnregisteredAdmission,
    PossibleUnregisteredDischarge,
    CleaningTooShort { duration_ms: Millis },
    OccupancyDuringCleaning,
    OccupancyWhileUnavailable,
    BadgeMismatch,
    CleaningBedOccupied,
    CleaningObservationUnknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub from: BedState,
    pub to: BedState,
    pub alerts: Vec<Alert>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejected {
    pub state: BedState,
    pub input: Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateConfig {
    pub t_discharge_alert_ms: Millis,
    pub t_min_cleaning_ms: Millis,
}

impl Default for StateConfig {
    fn default() -> Self {
        Self {
            t_discharge_alert_ms: 7_200_000,
            t_min_cleaning_ms: 1_200_000,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Bed {
    pub state: BedState,
    pub observation: Observation,
    cfg: StateConfig,
}

impl Bed {
    #[must_use]
    pub fn new(cfg: StateConfig) -> Self {
        Self {
            state: BedState::Available,
            observation: Observation::Unknown,
            cfg,
        }
    }

    /// Apply one event. Refused cleaning attempts preserve the session and
    /// include the reason in the outcome so the server can record it.
    ///
    /// # Errors
    /// Returns [`Rejected`] without changing the bed for commands that are
    /// invalid in its current state.
    pub fn apply(&mut self, now: Millis, input: Input) -> Result<Outcome, Rejected> {
        use BedState::{
            Available, Blocked, Cleaning, CleaningPending, Occupied, OccupiedAbsent, Reserved,
        };
        use Input::{
            BadgeTap, Block, CancelReservation, Discharge, ObservationLost, OccupancyDetected,
            Reserve, Tick, Unblock, VacancyDetected,
        };

        let from = self.state;
        let mut alerts = Vec::new();
        let to = match (from, input) {
            (Available, Reserve) => Reserved,
            (Reserved, CancelReservation) => Available,
            (Available, OccupancyDetected) => {
                alerts.push(Alert::UnregisteredAdmission);
                Occupied
            }
            (Reserved | Occupied | OccupiedAbsent { .. }, OccupancyDetected) => Occupied,
            (CleaningPending | Blocked, OccupancyDetected) => {
                alerts.push(Alert::OccupancyWhileUnavailable);
                from
            }
            (Cleaning { .. }, OccupancyDetected) => {
                alerts.push(Alert::OccupancyDuringCleaning);
                from
            }
            (Occupied, VacancyDetected) => OccupiedAbsent {
                since: now,
                alerted: false,
            },
            (
                OccupiedAbsent {
                    since,
                    alerted: false,
                },
                Tick,
            ) if now.saturating_sub(since) >= self.cfg.t_discharge_alert_ms => {
                alerts.push(Alert::PossibleUnregisteredDischarge);
                OccupiedAbsent {
                    since,
                    alerted: true,
                }
            }
            (_, ObservationLost | VacancyDetected | Tick) => from,
            (Occupied | OccupiedAbsent { .. }, Discharge) | (Blocked, Unblock) => CleaningPending,
            (CleaningPending, BadgeTap { staff }) => Cleaning {
                started_at: now,
                staff,
            },
            (Cleaning { started_at, staff }, BadgeTap { staff: tapped }) => {
                let duration_ms = now.saturating_sub(started_at);
                if tapped != staff {
                    alerts.push(Alert::BadgeMismatch);
                } else if duration_ms < self.cfg.t_min_cleaning_ms {
                    alerts.push(Alert::CleaningTooShort { duration_ms });
                } else {
                    match self.observation {
                        Observation::Occupied => alerts.push(Alert::CleaningBedOccupied),
                        Observation::Unknown => alerts.push(Alert::CleaningObservationUnknown),
                        Observation::Vacant => {}
                    }
                }
                if alerts.is_empty() { Available } else { from }
            }
            (_, Block) => Blocked,
            (_, Reserve | CancelReservation | Discharge | BadgeTap { .. } | Unblock) => {
                return Err(Rejected { state: from, input });
            }
        };

        self.observation = match input {
            OccupancyDetected => Observation::Occupied,
            VacancyDetected => Observation::Vacant,
            ObservationLost => Observation::Unknown,
            Reserve | CancelReservation | Discharge | BadgeTap { .. } | Block | Unblock | Tick => {
                self.observation
            }
        };
        self.state = to;
        Ok(Outcome { from, to, alerts })
    }
}

#[cfg(test)]
mod tests;
