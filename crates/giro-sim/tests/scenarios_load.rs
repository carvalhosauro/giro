use giro_sim::scenario::{FaultKind, Pose, load, load_dir};
use std::{collections::HashSet, fs, path::Path};

#[test]
fn library_loads() {
    let library = load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios")).unwrap();
    assert_eq!(library.len(), 9);
    assert_eq!(
        library
            .iter()
            .map(|s| &s.name)
            .collect::<HashSet<_>>()
            .len(),
        9
    );
    assert!(library.iter().all(|s| s.sample_hz == 10));
    assert_eq!(library[0].pose_at(59.9), Pose::Empty);
    assert_eq!(library[0].pose_at(60.0), Pose::LyingCenter);
    assert_eq!(library[0].pose_at(1260.0), Pose::Empty);
    assert!(library[3].nurse_at(60.0));
    assert!(!library[3].nurse_at(120.0));
    assert_eq!(library[6].faults.len(), 3);
    assert_eq!(library[7].faults[0].kind, FaultKind::Missing);
    assert_eq!(library[7].faults[1].kind, FaultKind::Stuck);
    assert_eq!(library[8].duration_s, 43_200);
}

#[test]
fn invalid_scenarios_are_errors_with_path() {
    let file = std::env::temp_dir().join(format!("giro-invalid-{}.toml", std::process::id()));
    for content in [
        "truth = []",
        "truth = [{at_s=1.0, pose='empty'}]",
        "truth = [{at_s=0.0, pose='empty'}, {at_s=8.0, pose='lying_left'}, {at_s=2.0, pose='empty'}]",
        "truth = [{at_s=0.0, pose='empty'}, {at_s=0.0, pose='lying_left'}]",
        "truth = [{at_s=0.0, pose='empty'}, {at_s=nan, pose='lying_left'}]",
        "truth = [{at_s=0.0, pose='flying'}]",
        "truth = [{at_s=0.0, pose='empty'}]\nnurse = [{from_s=8.0, to_s=7.0}]",
        "truth = [{at_s=0.0, pose='empty'}]\nsample_hz = 0",
        "truth = [{at_s=0.0, pose='empty'}]\nsample_hz = 3",
        "truth = [{at_s=0.0, pose='empty'}]\nfaults = [{from_s=0.0, target='a', kind='zero'}, {from_s=1.0, target='a', kind='noise'}]",
        "truth = [{at_s=0.0, pose='empty'}]\nfaults = [{from_s=0.0, target='radar', kind='out_of_range'}]",
    ] {
        fs::write(&file, format!("name='invalid'\nduration_s=10\n{content}\n")).unwrap();
        let err = load(&file).unwrap_err().to_string();
        assert!(err.contains(&file.display().to_string()), "{err}");
    }
    fs::remove_file(file).unwrap();
}
