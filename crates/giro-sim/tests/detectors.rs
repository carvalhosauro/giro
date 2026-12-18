use giro_core::{EdgeNode, NodeConfig, RadarReading, Sample};
use giro_sim::{
    detector::{Detector, V1Threshold, V2Fusion},
    physics::PhysicsConfig,
    run::{detect, generate},
    scenario::{Scenario, load},
};
use std::path::Path;

fn scenario(filename: &str) -> Scenario {
    load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios")
            .join(filename),
    )
    .unwrap()
}

#[test]
fn v1_uses_only_selected_channel() {
    let mut detectors = [
        V1Threshold::A,
        V1Threshold::B,
        V1Threshold::C,
        V1Threshold::D,
    ];
    let sample = Sample {
        pressure: [Some(500), Some(501), None, Some(0)],
        radar: None,
    };
    assert_eq!(
        detectors.map(|d| d.name()),
        ["v1-a", "v1-b", "v1-c", "v1-d"]
    );
    for (index, detector) in detectors.iter_mut().enumerate() {
        let expected = index == 1;
        assert_eq!(detector.step(0, &sample), expected);
        let mut altered = Sample {
            pressure: [Some(4095); 4],
            radar: Some(RadarReading {
                presence: true,
                moving: true,
            }),
        };
        altered.pressure[index] = sample.pressure[index];
        assert_eq!(detector.step(100, &altered), expected);
    }
}

#[test]
fn v2_matches_edge_node() {
    let sc = scenario("07-falha-canal.toml");
    let frames = generate(&sc, 0, &PhysicsConfig::default());
    let mut detector = V2Fusion(EdgeNode::new(NodeConfig::default()));
    assert_eq!(detector.name(), "v2");
    let decisions = detect(&frames, &mut detector);
    let mut node = EdgeNode::new(NodeConfig::default());
    assert_eq!(decisions.len(), 18_000);
    for (frame, occupied) in frames.iter().zip(decisions) {
        assert_eq!(node.step(frame.t_ms, &frame.sample).occupied, occupied);
    }
}

#[test]
fn generate_is_deterministic() {
    let sc = scenario("06-decubito-lateral.toml");
    let create = |seed| generate(&sc, seed, &PhysicsConfig::default());
    let frames = create(3);
    assert_eq!(frames, create(3));
    assert_ne!(frames, create(4));
}

#[test]
fn frames_follow_exact_sample_and_truth_boundaries() {
    let sc = scenario("01-admissao-alta.toml");
    let frames = generate(&sc, 42, &PhysicsConfig::default());
    assert_eq!(frames.len(), 15_600);
    assert_eq!(frames[600].t_ms, 60_000);
    assert!(!frames[599].truth);
    assert!(frames[600].truth);
    assert!(frames[12_599].truth);
    assert!(!frames[12_600].truth);
    assert_eq!(frames.last().unwrap().t_ms, 1_559_900);
}

#[test]
fn radar_faults_change_at_cycle_boundary() {
    let sc = scenario("08-falha-radar.toml");
    let frames = generate(&sc, 42, &PhysicsConfig::default());
    assert!(
        frames[..15_600]
            .iter()
            .all(|frame| frame.sample.radar.is_none())
    );
    assert!(
        frames[15_600..]
            .iter()
            .all(|frame| frame.sample.radar.is_some_and(|r| !r.presence))
    );
    assert!(frames[16_200].truth);
}
