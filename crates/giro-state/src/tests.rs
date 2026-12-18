use super::*;
use BedState::{Available, Blocked, Cleaning, CleaningPending, Occupied, OccupiedAbsent, Reserved};
use Input::{
    BadgeTap, Block, CancelReservation, Discharge, ObservationLost, OccupancyDetected, Reserve,
    Tick, Unblock, VacancyDetected,
};

const TAP: Input = BadgeTap { staff: 7 };
const CLEANING: BedState = Cleaning {
    started_at: 100,
    staff: 7,
};
const ABSENT: BedState = OccupiedAbsent {
    since: 100,
    alerted: false,
};
const STATES: [BedState; 7] = [
    Available,
    Reserved,
    Occupied,
    ABSENT,
    CleaningPending,
    CLEANING,
    Blocked,
];

fn bed_in(state: BedState) -> Bed {
    let mut bed = Bed::new(StateConfig::default());
    bed.state = state;
    bed
}

fn check(bed: &mut Bed, now: Millis, input: Input, to: BedState, alerts: &[Alert]) {
    let from = bed.state;
    let outcome = bed.apply(now, input).unwrap();
    assert_eq!(outcome.from, from);
    assert_eq!(outcome.to, to, "{from:?} + {input:?}");
    assert_eq!(outcome.alerts, alerts, "{from:?} + {input:?}");
    assert_eq!(bed.state, to);
}

#[test]
fn starts_available_without_observation() {
    let bed = Bed::new(StateConfig::default());
    assert_eq!(bed.state, Available);
    assert_eq!(bed.observation, Observation::Unknown);
}

#[test]
fn reservation_admission_absence_and_discharge() {
    for (from, input, to) in [
        (Available, Reserve, Reserved),
        (Reserved, CancelReservation, Available),
        (Reserved, OccupancyDetected, Occupied),
        (Occupied, VacancyDetected, ABSENT),
        (ABSENT, OccupancyDetected, Occupied),
        (Occupied, Discharge, CleaningPending),
        (ABSENT, Discharge, CleaningPending),
        (CleaningPending, TAP, CLEANING),
        (Blocked, Unblock, CleaningPending),
    ] {
        check(&mut bed_in(from), 100, input, to, &[]);
    }
}

#[test]
fn unregistered_admission_alerts() {
    let mut bed = bed_in(Available);
    check(
        &mut bed,
        0,
        OccupancyDetected,
        Occupied,
        &[Alert::UnregisteredAdmission],
    );
    check(&mut bed, 10, OccupancyDetected, Occupied, &[]);
}

#[test]
fn invalid_commands_leave_bed_unchanged() {
    for state in STATES {
        let mut bed = bed_in(state);
        for (input, allowed) in [
            (Reserve, state == Available),
            (CancelReservation, state == Reserved),
            (Discharge, matches!(state, Occupied | OccupiedAbsent { .. })),
            (TAP, matches!(state, CleaningPending | Cleaning { .. })),
            (Unblock, state == Blocked),
        ] {
            if !allowed {
                assert_eq!(bed.apply(0, input), Err(Rejected { state, input }));
                assert_eq!(bed.state, state);
                assert_eq!(bed.observation, Observation::Unknown);
            }
        }
    }
}

#[test]
fn sensor_inputs_always_update_observation_and_never_release_a_bed() {
    for state in STATES {
        for (input, observation) in [
            (OccupancyDetected, Observation::Occupied),
            (VacancyDetected, Observation::Vacant),
            (ObservationLost, Observation::Unknown),
            (Tick, Observation::Occupied),
        ] {
            let mut bed = bed_in(state);
            bed.observation = Observation::Occupied;
            let outcome = bed.apply(10_000_000, input).unwrap();
            assert_eq!(bed.observation, observation);
            if state != Available {
                assert_ne!(outcome.to, Available);
            }
        }
    }
}

#[test]
fn occupancy_while_unavailable_alerts_without_admission() {
    for state in [CleaningPending, Blocked] {
        check(
            &mut bed_in(state),
            0,
            OccupancyDetected,
            state,
            &[Alert::OccupancyWhileUnavailable],
        );
    }
}

#[test]
fn discharge_alert_fires_once_per_absence() {
    let mut bed = bed_in(ABSENT);
    let alerted = OccupiedAbsent {
        since: 100,
        alerted: true,
    };
    check(&mut bed, 0, Tick, ABSENT, &[]);
    check(&mut bed, 500, VacancyDetected, ABSENT, &[]);
    check(&mut bed, 7_200_099, Tick, ABSENT, &[]);
    check(
        &mut bed,
        7_200_100,
        Tick,
        alerted,
        &[Alert::PossibleUnregisteredDischarge],
    );
    check(&mut bed, 7_300_000, Tick, alerted, &[]);
    check(&mut bed, 7_400_000, OccupancyDetected, Occupied, &[]);
    check(
        &mut bed,
        7_500_000,
        VacancyDetected,
        OccupiedAbsent {
            since: 7_500_000,
            alerted: false,
        },
        &[],
    );
}

#[test]
fn custom_times_apply_at_the_exact_boundary() {
    let mut bed = Bed::new(StateConfig {
        t_discharge_alert_ms: 120,
        t_min_cleaning_ms: 30,
    });
    bed.apply(0, OccupancyDetected).unwrap();
    bed.apply(10, VacancyDetected).unwrap();
    assert_eq!(bed.apply(129, Tick).unwrap().alerts, []);
    assert_eq!(
        bed.apply(130, Tick).unwrap().alerts,
        [Alert::PossibleUnregisteredDischarge]
    );
    bed.apply(140, Discharge).unwrap();
    bed.apply(150, TAP).unwrap();
    assert_eq!(
        bed.apply(179, TAP).unwrap().alerts,
        [Alert::CleaningTooShort { duration_ms: 29 }]
    );
    check(&mut bed, 180, TAP, Available, &[]);
}

#[test]
fn cleaning_checks_staff_then_duration_then_observation() {
    let mut bed = bed_in(CLEANING);
    check(
        &mut bed,
        99,
        BadgeTap { staff: 8 },
        CLEANING,
        &[Alert::BadgeMismatch],
    );
    check(
        &mut bed,
        99,
        TAP,
        CLEANING,
        &[Alert::CleaningTooShort { duration_ms: 0 }],
    );
    check(
        &mut bed,
        1_200_099,
        TAP,
        CLEANING,
        &[Alert::CleaningTooShort {
            duration_ms: 1_199_999,
        }],
    );
    check(
        &mut bed,
        1_200_100,
        TAP,
        CLEANING,
        &[Alert::CleaningObservationUnknown],
    );
    check(&mut bed, 1_200_101, VacancyDetected, CLEANING, &[]);
    check(
        &mut bed,
        1_200_102,
        BadgeTap { staff: 8 },
        CLEANING,
        &[Alert::BadgeMismatch],
    );
    check(&mut bed, 1_200_103, TAP, Available, &[]);
}

#[test]
fn cleaning_requires_new_tap_after_vacancy() {
    let mut bed = bed_in(Occupied);
    bed.apply(0, OccupancyDetected).unwrap();
    check(&mut bed, 10, Discharge, CleaningPending, &[]);
    check(&mut bed, 100, TAP, CLEANING, &[]);
    check(
        &mut bed,
        1_200_100,
        TAP,
        CLEANING,
        &[Alert::CleaningBedOccupied],
    );
    check(&mut bed, 1_200_200, VacancyDetected, CLEANING, &[]);
    check(&mut bed, 1_200_300, ObservationLost, CLEANING, &[]);
    check(
        &mut bed,
        1_200_400,
        TAP,
        CLEANING,
        &[Alert::CleaningObservationUnknown],
    );
    check(&mut bed, 1_200_500, VacancyDetected, CLEANING, &[]);
    check(&mut bed, 1_200_600, TAP, Available, &[]);
}

#[test]
fn occupancy_during_cleaning_prevents_release() {
    let mut bed = bed_in(CLEANING);
    check(&mut bed, 200, VacancyDetected, CLEANING, &[]);
    check(
        &mut bed,
        600_000,
        OccupancyDetected,
        CLEANING,
        &[Alert::OccupancyDuringCleaning],
    );
    check(
        &mut bed,
        1_200_100,
        TAP,
        CLEANING,
        &[Alert::CleaningBedOccupied],
    );
}

#[test]
fn blocking_interrupts_cleaning_and_requires_a_fresh_start() {
    for state in STATES {
        let mut bed = bed_in(state);
        bed.observation = Observation::Vacant;
        check(&mut bed, 200, Block, Blocked, &[]);
        check(&mut bed, 300, Unblock, CleaningPending, &[]);
        let next = Cleaning {
            started_at: 1_200_100,
            staff: 7,
        };
        check(&mut bed, 1_200_100, TAP, next, &[]);
        assert_eq!(bed.observation, Observation::Vacant);
    }
}
