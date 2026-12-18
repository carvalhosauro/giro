use std::{fs, path::Path, process::Command};

fn run(input: &Path, out: &Path, extra: &[&str]) {
    let status = Command::new(env!("CARGO_BIN_EXE_giro-eval"))
        .args(["run", "--seeds", "3", "--scenarios"])
        .arg(input)
        .arg("--out")
        .arg(out)
        .args(extra)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn two_runs_are_byte_identical() {
    let root = std::env::temp_dir().join(format!("giro-eval-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("case.toml"),
        r#"
        name = "test"
        duration_s = 120
        truth = [{ at_s = 0.0, pose = "lying_center" }, { at_s = 60.0, pose = "empty" }]
    "#,
    )
    .unwrap();
    let (a, b, c) = (root.join("a"), root.join("b"), root.join("c"));
    run(&root, &a, &[]);
    run(&root, &b, &[]);
    run(&root, &c, &["--skip-sweep"]);
    for name in [
        "runs.csv",
        "events.csv",
        "fig-latency.svg",
        "summary.md",
        "sweep.csv",
        "fig-sweep.svg",
    ] {
        let bytes = fs::read(a.join(name)).unwrap();
        assert_ne!(bytes.len(), 0);
        assert_eq!(bytes, fs::read(b.join(name)).unwrap(), "{name}");
        if matches!(name, "runs.csv" | "events.csv" | "fig-latency.svg") {
            assert_eq!(bytes, fs::read(c.join(name)).unwrap(), "{name}");
        }
    }
    assert!(!c.join("sweep.csv").exists());
    assert!(!c.join("fig-sweep.svg").exists());
    assert_eq!(
        fs::read_to_string(a.join("runs.csv"))
            .unwrap()
            .lines()
            .count(),
        16
    );
    events_reconcile_with_runs(&a);
    fs::remove_dir_all(root).unwrap();
}

fn events_reconcile_with_runs(out: &Path) {
    let events = csv::Reader::from_path(out.join("events.csv"))
        .unwrap()
        .records()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut checked = 0;
    for run in csv::Reader::from_path(out.join("runs.csv"))
        .unwrap()
        .records()
    {
        let row = run.unwrap();
        for (direction, counts, quantiles) in [("entry", 9, 15), ("exit", 12, 17)] {
            let mut times = Vec::new();
            let mut missed = 0;
            let mut spurious = 0;
            for e in events
                .iter()
                .filter(|e| e.iter().take(3).eq(row.iter().take(3)) && &e[3] == direction)
            {
                checked += 1;
                match &e[4] {
                    "matched" => {
                        let latency = e[6].parse::<u64>().unwrap() - e[5].parse::<u64>().unwrap();
                        assert_eq!(e[7], latency.to_string());
                        times.push(latency);
                    }
                    "missed" => {
                        assert!(e[6].is_empty() && e[7].is_empty());
                        missed += 1;
                    }
                    "false" => {
                        assert!(e[5].is_empty() && e[7].is_empty());
                        spurious += 1;
                    }
                    status => panic!("unexpected status: {status}"),
                }
            }
            for (i, expected) in [times.len(), missed, spurious].into_iter().enumerate() {
                assert_eq!(row[counts + i], expected.to_string());
            }
            times.sort_unstable();
            for (i, p) in [50, 95].into_iter().enumerate() {
                let rank = (times.len() * p).div_ceil(100);
                let value = if rank == 0 {
                    String::new()
                } else {
                    times[rank - 1].to_string()
                };
                assert_eq!(row[quantiles + i], value);
            }
        }
    }
    assert_eq!(checked, events.len());
}
