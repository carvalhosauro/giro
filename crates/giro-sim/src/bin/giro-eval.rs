use clap::Parser;
use giro_core::{EdgeNode, NodeConfig};
use giro_sim::{
    detector::{Detector, V1Threshold, V2Fusion},
    figures,
    metrics::evaluate,
    physics::PhysicsConfig,
    report::{self, RunRow},
    run::{detect, generate},
    scenario::load_dir,
    sweep::Sweep,
};
use std::{
    error::Error,
    fmt::Write as _,
    fs::{self, File},
    io::Write,
    path::PathBuf,
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(
    name = "giro-eval",
    version,
    about = "Avaliação offline de ocupação de leitos"
)]
enum Cli {
    /// Simula os cenários e grava tabelas, eventos e figuras.
    Run(Options),
}

#[derive(clap::Args)]
struct Options {
    /// Diretório com os cenários TOML.
    #[arg(long, default_value = "scenarios")]
    scenarios: PathBuf,
    /// Número de sementes por cenário, a partir de zero.
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..))]
    seeds: u64,
    /// Diretório de saída.
    #[arg(long, default_value = "results")]
    out: PathBuf,
    /// Tempos de entrada da varredura em ms.
    #[arg(long, value_delimiter = ',', default_value = "1000,3000,5000,10000", value_parser = clap::value_parser!(u64).range(1..))]
    t_on: Vec<u64>,
    /// Tempos de saída da varredura em ms.
    #[arg(long, value_delimiter = ',', default_value = "10000,20000,30000,60000", value_parser = clap::value_parser!(u64).range(1..))]
    t_off: Vec<u64>,
    /// Gera a avaliação principal e a CDF sem a varredura.
    #[arg(long)]
    skip_sweep: bool,
}

impl Options {
    fn command(&self) -> String {
        let mut cmd = format!(
            "cargo run --locked --release -p giro-sim --bin giro-eval -- run --seeds {}",
            self.seeds
        );
        if self.scenarios != std::path::Path::new("scenarios") {
            let path = self.scenarios.to_string_lossy().replace('\'', "'\\''");
            let _ = write!(cmd, " --scenarios '{path}'");
        }
        if self.skip_sweep {
            cmd.push_str(" --skip-sweep");
        } else {
            for (option, times) in [(" --t-on ", &self.t_on), (" --t-off ", &self.t_off)] {
                cmd.push_str(option);
                cmd.push_str(
                    &times
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
        }
        cmd
    }
}

fn run(mut options: Options) -> Result<()> {
    for times in [&mut options.t_on, &mut options.t_off] {
        times.sort_unstable();
        times.dedup();
    }
    let scenarios = load_dir(&options.scenarios)?;
    let out = &options.out;
    fs::create_dir_all(out)?;
    let physics = PhysicsConfig::default();
    let config = NodeConfig {
        calibration: physics.calibration(),
        ..NodeConfig::default()
    };
    let mut grid = (!options.skip_sweep).then(|| Sweep::new(&options.t_on, &options.t_off));
    let mut rows = Vec::new();
    for scenario in scenarios {
        eprintln!("Simulando {}…", scenario.name);
        for seed in 0..options.seeds {
            let frames = generate(&scenario, seed, &physics);
            let mut record = |detector: &mut dyn Detector| {
                rows.push(RunRow {
                    scenario: scenario.name.clone(),
                    seed,
                    detector: detector.name(),
                    metrics: evaluate(&frames, &detect(&frames, detector)),
                });
            };
            for mut baseline in [
                V1Threshold::A,
                V1Threshold::B,
                V1Threshold::C,
                V1Threshold::D,
            ] {
                record(&mut baseline);
            }
            record(&mut V2Fusion(EdgeNode::new(config)));
            if let Some(grid) = &mut grid {
                grid.add_trace(&frames);
            }
        }
    }
    report::write_runs_csv(&rows, File::create(out.join("runs.csv"))?)?;
    let events = out.join("events.csv");
    report::write_events_csv(&rows, File::create(&events)?)?;
    figures::latency(&events, &out.join("fig-latency.svg"))?;
    let mut summary = Vec::new();
    report::write_summary_md(&rows, &config, &options.command(), &mut summary)?;
    if let Some(grid) = grid {
        let sweep_csv = out.join("sweep.csv");
        let mut writer = csv::Writer::from_path(&sweep_csv)?;
        for row in grid.rows() {
            writer.serialize(row)?;
        }
        writer.flush()?;
        figures::sweep(&sweep_csv, &out.join("fig-sweep.svg"))?;
        writeln!(
            summary,
            "\n## Sensibilidade\n\nA [varredura de tempos de confirmação](sweep.csv) usa os mesmos cenários e sementes. A comparação principal mantém os parâmetros iniciais.\n\n![Acurácia da v2 por tempos de entrada e saída](fig-sweep.svg)"
        )?;
    }
    let path = out.join("summary.md");
    fs::write(&path, summary)?;
    println!("{} execuções. Relatório em {}", rows.len(), path.display());
    Ok(())
}

fn main() -> ExitCode {
    let Cli::Run(options) = Cli::parse();
    if let Err(error) = run(options) {
        eprintln!("Falha na avaliação: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
