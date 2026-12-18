use giro_core::{EdgeNode, NodeConfig};
use giro_sim::{
    detector::V2Fusion,
    metrics::{evaluate, percentile},
    physics::PhysicsConfig,
    run::{detect, generate},
    scenario::load,
    sweep::sweep,
};
use std::path::Path;

#[test]
fn sweep_matches_standalone_runs() {
    let scenario = load(Path::new("../../scenarios/01-admissao-alta.toml")).unwrap();
    let frames = generate(&scenario, 0, &PhysicsConfig::default());
    let rows = sweep(&[scenario], 1, &[1000, 5000], &[10000, 60000]);
    assert_eq!(rows.len(), 4);
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        assert!(seen.insert((row.t_on_ms, row.t_off_ms)));
        let mut config = NodeConfig::default();
        config.integrator.t_on_ms = row.t_on_ms;
        config.integrator.t_off_ms = row.t_off_ms;
        let detected = detect(&frames, &mut V2Fusion(EdgeNode::new(config)));
        let metrics = evaluate(&frames, &detected);
        assert_eq!(row.accuracy, format!("{:.4}", metrics.confusion.accuracy()));
        assert_eq!(row.f1, format!("{:.4}", metrics.confusion.f1()));
        assert_eq!(
            row.false_transitions,
            metrics.entries.false_count() + metrics.exits.false_count()
        );
        assert_eq!(
            row.entry_p50_ms,
            percentile(&metrics.entries.latencies_ms(), 0.5)
        );
        assert_eq!(row.exit_p50_ms, Some(row.t_off_ms));
        assert_eq!(row.entry_p50_ms, Some(row.t_on_ms));
    }
}
