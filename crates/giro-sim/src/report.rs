//! Deterministic per-run and per-event exports for the offline experiment.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
};

use giro_core::NodeConfig;

use crate::metrics::{Event, EventStats, MATCH_WINDOW_MS, RunMetrics, percentile};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRow {
    pub scenario: String,
    pub seed: u64,
    pub detector: &'static str,
    pub metrics: RunMetrics,
}

/// Pool raw observations before calculating ratios or percentiles.
pub fn aggregate<'a>(runs: impl Iterator<Item = &'a RunMetrics>) -> RunMetrics {
    let mut total = RunMetrics::default();
    for run in runs {
        total.confusion += run.confusion;
        total.entries.events.extend_from_slice(&run.entries.events);
        total.exits.events.extend_from_slice(&run.exits.events);
    }
    total
}

fn ordered(rows: &[RunRow]) -> Vec<&RunRow> {
    let mut sorted: Vec<_> = rows.iter().collect();
    sorted.sort_unstable_by_key(|row| (&row.scenario, row.seed, row.detector));
    sorted
}

fn quantiles(stats: &EventStats) -> (Option<u64>, Option<u64>) {
    let mut latencies = stats.latencies_ms();
    latencies.sort_unstable();
    (percentile(&latencies, 0.50), percentile(&latencies, 0.95))
}

/// Write one row per scenario, seed and detector, including runs without events.
///
/// # Errors
/// Propagates CSV encoding and output errors.
pub fn write_runs_csv(rows: &[RunRow], w: impl Write) -> io::Result<()> {
    let mut csv = csv::Writer::from_writer(w);
    csv.write_record("scenario,seed,detector,tp,fp,tn,fn,accuracy,f1,entries_matched,entries_missed,entries_false,exits_matched,exits_missed,exits_false,entry_p50_ms,entry_p95_ms,exit_p50_ms,exit_p95_ms".split(','))?;
    for row in ordered(rows) {
        let RunMetrics {
            confusion: c,
            entries,
            exits,
        } = &row.metrics;
        csv.serialize((
            &row.scenario,
            row.seed,
            row.detector,
            c.tp,
            c.fp,
            c.tn,
            c.fn_,
            format!("{:.4}", c.accuracy()),
            format!("{:.4}", c.f1()),
            (entries.matched(), entries.missed(), entries.false_count()),
            (exits.matched(), exits.missed(), exits.false_count()),
            quantiles(entries),
            quantiles(exits),
        ))?;
    }
    csv.flush()
}

/// Write matched, missed and spurious events in reference-time order.
///
/// # Errors
/// Propagates CSV encoding and output errors.
pub fn write_events_csv(rows: &[RunRow], w: impl Write) -> io::Result<()> {
    let mut csv = csv::Writer::from_writer(w);
    csv.write_record(
        "scenario,seed,detector,direction,status,truth_ms,detected_ms,latency_ms".split(','),
    )?;
    for row in ordered(rows) {
        let mut events = Vec::new();
        for (direction, stats) in [
            ("entry", &row.metrics.entries),
            ("exit", &row.metrics.exits),
        ] {
            for &event in &stats.events {
                let (reference, status, truth, detected) = match event {
                    Event::Matched {
                        truth_ms,
                        detected_ms,
                    } => (truth_ms, "matched", Some(truth_ms), Some(detected_ms)),
                    Event::Missed { truth_ms } => (truth_ms, "missed", Some(truth_ms), None),
                    Event::False { detected_ms } => (detected_ms, "false", None, Some(detected_ms)),
                };
                events.push((reference, direction, status, truth, detected));
            }
        }
        events.sort_unstable();
        for (_, direction, status, truth, detected) in events {
            let latency = truth.zip(detected).map(|(t, d)| d - t);
            csv.serialize((
                &row.scenario,
                row.seed,
                row.detector,
                direction,
                status,
                truth,
                detected,
                latency,
            ))?;
        }
    }
    csv.flush()
}

fn direction_cells(stats: &EventStats) -> String {
    let times = match quantiles(stats) {
        (Some(p50), Some(p95)) => format!("{p50} / {p95}"),
        _ => "—".to_owned(),
    };
    format!(
        "{} / {} / {} | {times}",
        stats.matched(),
        stats.missed(),
        stats.false_count()
    )
}

fn write_group(
    w: &mut impl Write,
    scenario: &str,
    detector: &str,
    runs: &[&RunMetrics],
) -> io::Result<()> {
    let metrics = aggregate(runs.iter().copied());
    let name = scenario.replace('|', "\\|").replace(['\r', '\n'], " ");
    writeln!(
        w,
        "| {name} | {detector} | {:.4} | {:.4} | {} | {} |",
        metrics.confusion.accuracy(),
        metrics.confusion.f1(),
        direction_cells(&metrics.entries),
        direction_cells(&metrics.exits)
    )
}

/// Produce the Portuguese results table and reproducibility notes.
///
/// # Errors
/// Propagates errors from the output writer.
pub fn write_summary_md(
    rows: &[RunRow],
    params: &NodeConfig,
    command: &str,
    mut w: impl Write,
) -> io::Result<()> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut totals = BTreeMap::<_, Vec<_>>::new();
    let mut seeds = BTreeSet::new();
    for row in rows {
        groups
            .entry((&row.scenario, row.detector))
            .or_default()
            .push(&row.metrics);
        totals.entry(row.detector).or_default().push(&row.metrics);
        seeds.insert(row.seed);
    }

    let i = params.integrator;
    let h = params.health;
    let seeds = seeds
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    writeln!(w, "# Giro · Avaliação offline de ocupação\n")?;
    writeln!(
        w,
        "Cada detector recebe as mesmas amostras simuladas. O circuito v1 do Cirkit Design não definiu a posição do único FSR. As quatro hipóteses usam leitura acima de 500 na escala simulada de 0 a {}. A e B ficam na cabeceira, à esquerda e à direita. C e D ficam nos pés, na mesma ordem. A v2 combina os quatro canais e o radar. As medições descrevem o modelo simulado, sem validação em colchão real.\n",
        h.adc_max
    )?;
    writeln!(w, "## Resultados\n")?;
    writeln!(
        w,
        "Cada direção mostra **pares / perdas / falsas** e **p50 / p95** em milissegundos. O traço indica ausência de pares. Os percentis usam todas as latências pareadas em cada grupo. A acurácia e o F1 usam a soma das matrizes de confusão, com maior peso para cenários com mais amostras.\n"
    )?;
    writeln!(
        w,
        "| Cenário | Detector | Acurácia | F1 | Entradas | p50 / p95 (ms) | Saídas | p50 / p95 (ms) |"
    )?;
    writeln!(w, "|---|---|---:|---:|---:|---:|---:|---:|")?;
    for ((scenario, detector), runs) in groups {
        write_group(&mut w, scenario, detector, &runs)?;
    }
    for (detector, runs) in totals {
        write_group(&mut w, "Total", detector, &runs)?;
    }
    writeln!(
        w,
        "\n![Distribuição acumulada de latência por detector (CDF)](fig-latency.svg)\n"
    )?;
    writeln!(
        w,
        "[Execuções e matrizes de confusão](runs.csv) · [Eventos individuais](events.csv)\n"
    )?;
    writeln!(w, "## Reprodução\n\n```sh\n{command}\n```\n")?;
    writeln!(w, "- Sementes usadas em cada cenário — {seeds}.")?;
    writeln!(
        w,
        "- Cada mudança real aceita a primeira detecção do mesmo tipo em até {MATCH_WINDOW_MS} ms e antes da próxima mudança real."
    )?;
    writeln!(
        w,
        "- Pesos da v2 em ordem A, B, C, D e radar — {:.4?}. Calibração de vazio {:?} e de ocupação {:?}.",
        params.weights, params.calibration.empty, params.calibration.occupied
    )?;
    writeln!(
        w,
        "- Entrada com limiar {:.4} por {} ms de evidência. Saída com limiar {:.4} por {} ms contínuos. Intervalo máximo entre leituras de {} ms.",
        i.theta_on, i.t_on_ms, i.theta_off, i.t_off_ms, i.max_dt_ms
    )?;
    writeln!(
        w,
        "- Canal travado com variação de até {} por {} ms. Discordância por {} ms com limites {:.4} e {:.4}.",
        h.stuck_epsilon, h.stuck_window_ms, h.disagree_ms, h.vote_low, h.vote_high
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(seed: u64) -> RunRow {
        RunRow {
            scenario: "leito, 1".to_owned(),
            seed,
            detector: "v2",
            metrics: RunMetrics::default(),
        }
    }

    #[test]
    fn events_keep_zero_and_order_and_leave_missing_fields_empty() {
        let mut first = row(0);
        first.metrics.entries.events = vec![
            Event::Matched {
                truth_ms: 100,
                detected_ms: 100,
            },
            Event::Missed { truth_ms: 300 },
        ];
        first.metrics.exits.events = vec![Event::False { detected_ms: 200 }];
        let mut second = row(1);
        second.metrics.exits.events = vec![Event::Matched {
            truth_ms: 0,
            detected_ms: 10,
        }];
        let mut csv = Vec::new();
        write_events_csv(&[second, first], &mut csv).unwrap();
        assert_eq!(
            String::from_utf8(csv).unwrap(),
            "scenario,seed,detector,direction,status,truth_ms,detected_ms,latency_ms\n\
            \"leito, 1\",0,v2,entry,matched,100,100,0\n\
            \"leito, 1\",0,v2,exit,false,,200,\n\
            \"leito, 1\",0,v2,entry,missed,300,,\n\
            \"leito, 1\",1,v2,exit,matched,0,10,10\n"
        );
    }

    #[test]
    fn runs_keep_direction_counts_and_percentiles_separate() {
        let mut run = row(0);
        run.metrics.entries.events = vec![
            Event::Matched {
                truth_ms: 20,
                detected_ms: 20,
            },
            Event::Matched {
                truth_ms: 200,
                detected_ms: 230,
            },
            Event::Missed { truth_ms: 800 },
        ];
        run.metrics.exits.events = vec![
            Event::False { detected_ms: 10 },
            Event::Matched {
                truth_ms: 100,
                detected_ms: 150,
            },
        ];
        let mut csv = Vec::new();
        write_runs_csv(&[run], &mut csv).unwrap();
        let text = String::from_utf8(csv).unwrap();
        assert!(text.ends_with(",2,1,0,1,0,1,0,30,50,50\n"));
    }

    #[test]
    fn no_events_means_no_percentiles() {
        let rows = [row(0)];
        let mut runs = Vec::new();
        write_runs_csv(&rows, &mut runs).unwrap();
        let mut reader = csv::Reader::from_reader(runs.as_slice());
        assert_eq!(reader.headers().unwrap().len(), 19);
        let run = reader.records().next().unwrap().unwrap();
        assert_eq!(&run[0], "leito, 1");
        assert_eq!(&run[7], "0.0000");
        assert!(run.iter().skip(15).all(str::is_empty));
        let mut events = Vec::new();
        write_events_csv(&rows, &mut events).unwrap();
        assert_eq!(String::from_utf8(events).unwrap().lines().count(), 1);
    }

    #[test]
    fn summary_pools_samples_and_latency_observations() {
        let mut first = row(0);
        first.metrics.confusion.tp = 3;
        first.metrics.entries.events = [30, 10, 20]
            .map(|detected_ms| Event::Matched {
                truth_ms: 0,
                detected_ms,
            })
            .to_vec();
        let mut second = row(1);
        second.metrics.confusion.fp = 1;
        second.metrics.entries.events = vec![Event::Matched {
            truth_ms: 0,
            detected_ms: 90,
        }];
        let mut output = Vec::new();
        write_summary_md(
            &[first, second],
            &NodeConfig::default(),
            "giro-eval run",
            &mut output,
        )
        .unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(
            text.contains("| Total | v2 | 0.7500 | 0.8571 | 4 / 0 / 0 | 20 / 90 | 0 / 0 / 0 | — |")
        );
        assert!(text.contains("giro-eval run"));
        assert!(text.contains("fig-latency.svg"));
    }
}
