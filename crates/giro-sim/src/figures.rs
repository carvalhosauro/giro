//! Rebuild the figures directly from the published CSV files.
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    io::Read,
    path::Path,
};

use plotters::{
    coord::Shift,
    prelude::{
        ChartBuilder, Color, DrawingArea, HSLColor, IntoDrawingArea, IntoFont, LineSeries,
        PathElement, RGBColor, SVGBackend, WHITE,
    },
    style::text_anchor::{HPos, Pos, VPos},
};
use serde::Deserialize;

type FigureResult<T> = Result<T, Box<dyn Error>>;
type Canvas<'a> = DrawingArea<SVGBackend<'a>, Shift>;

const INK: RGBColor = RGBColor(25, 45, 65);
const MUTED: RGBColor = RGBColor(67, 87, 105);
const GRID: RGBColor = RGBColor(221, 230, 236);
const DETECTORS: [(&str, RGBColor); 5] = [
    ("v1-a", RGBColor(38, 98, 173)),
    ("v1-b", RGBColor(186, 87, 15)),
    ("v1-c", RGBColor(129, 69, 163)),
    ("v1-d", RGBColor(185, 46, 102)),
    ("v2", RGBColor(0, 116, 105)),
];

fn label(
    canvas: &Canvas<'_>,
    text: &str,
    at: (i32, i32),
    size: u32,
    color: RGBColor,
    align: HPos,
) -> FigureResult<()> {
    let font = ("sans-serif", size).into_font();
    let style = font.color(&color).pos(Pos::new(align, VPos::Center));
    canvas.draw_text(text, &style, at)?;
    Ok(())
}

#[derive(Deserialize)]
struct Event {
    detector: String,
    direction: String,
    status: String,
    latency_ms: Option<u32>,
}

#[derive(Default)]
struct Series {
    times: Vec<u32>,
    missed: usize,
    spurious: usize,
}

type Panels = [[Series; DETECTORS.len()]; 2];

fn read_events(csv: impl Read) -> FigureResult<Panels> {
    let mut panels = Panels::default();
    for event in csv::Reader::from_reader(csv).deserialize::<Event>() {
        let event = event?;
        let direction = match event.direction.as_str() {
            "entry" => 0,
            "exit" => 1,
            _ => return Err(format!("Direção inválida: {}", event.direction).into()),
        };
        let detector = DETECTORS
            .iter()
            .position(|&(id, _)| event.detector == id)
            .ok_or_else(|| format!("Detector desconhecido: {}", event.detector))?;
        let series = &mut panels[direction][detector];
        match (event.status.as_str(), event.latency_ms) {
            ("matched", Some(ms)) => series.times.push(ms),
            ("missed", None) => series.missed += 1,
            ("false", None) => series.spurious += 1,
            _ => return Err("Status e latência incompatíveis em events.csv".into()),
        }
    }
    Ok(panels)
}

// A tied sample produces a single vertical jump, including at zero.
fn stairs(times: &mut [u32], end: u32) -> FigureResult<Vec<(u32, f64)>> {
    let mut points = Vec::new();
    if times.is_empty() {
        return Ok(points);
    }
    times.sort_unstable();
    if times[0] > 0 {
        points.push((0, 0.0));
    }
    let n = f64::from(u32::try_from(times.len())?);
    let mut count = 0_u32;
    for group in times.chunk_by(|a, b| a == b) {
        points.push((group[0], f64::from(count) / n));
        count += u32::try_from(group.len())?;
        points.push((group[0], f64::from(count) / n));
    }
    points.push((end, 1.0));
    Ok(points)
}

/// Render empirical CDFs for entries and exits, grouped by detector.
///
/// # Errors
/// Propagates invalid event rows, drawing errors and file I/O failures.
pub fn latency(events_csv: &Path, svg: &Path) -> FigureResult<()> {
    let mut data = read_events(fs::File::open(events_csv)?)?;
    let mut output = String::new();
    draw_latency(&mut data, &mut output)?;
    Ok(fs::write(svg, output)?)
}

fn draw_latency(data: &mut Panels, svg: &mut String) -> FigureResult<()> {
    let canvas = SVGBackend::with_string(svg, (1200, 745)).into_drawing_area();
    canvas.fill(&WHITE)?;
    label(
        &canvas,
        "Tempo até a detecção da mudança de ocupação",
        (30, 32),
        30,
        INK,
        HPos::Left,
    )?;
    label(
        &canvas,
        "Distribuição acumulada (CDF) dos eventos pareados em todos os cenários. Curvas coincidentes se sobrepõem.",
        (30, 66),
        19,
        MUTED,
        HPos::Left,
    )?;
    let panels = canvas.margin(97, 18, 16, 16).split_evenly((1, 2));
    for ((panel, series), title) in panels.iter().zip(data).zip(["Entrada", "Saída"]) {
        label(panel, title, (14, 15), 24, INK, HPos::Left)?;
        let (plot, table) = panel.split_vertically(405);
        let max = series
            .iter()
            .flat_map(|s| &s.times)
            .copied()
            .max()
            .unwrap_or(0);
        // Leave space for the final plateau even when the jump is on a tick.
        let end = max
            .saturating_add(500)
            .div_ceil(5000)
            .checked_mul(5000)
            .ok_or("Latência inválida")?;
        let mut chart = ChartBuilder::on(&plot)
            .margin_top(50)
            .margin_right(32)
            .margin_left(6)
            .x_label_area_size(62)
            .y_label_area_size(65)
            .build_cartesian_2d(0..end, 0.0_f64..1.0)?;
        chart
            .configure_mesh()
            .x_labels(7)
            .y_labels(6)
            .x_label_formatter(&|x| (f64::from(*x) / 1000.0).to_string())
            .y_label_formatter(&|y| format!("{:.0}%", y * 100.0))
            .x_desc("Latência (s)")
            .axis_style(MUTED)
            .light_line_style(WHITE)
            .bold_line_style(GRID)
            .label_style(("sans-serif", 17).into_font().color(&MUTED))
            .draw()?;
        label(&table, "Detector", (20, 28), 17, MUTED, HPos::Left)?;
        for (name, x) in [("Pares", 265), ("Perdas", 395), ("Falsas", 548)] {
            label(&table, name, (x, 28), 17, MUTED, HPos::Right)?;
        }
        for ((sample, (name, color)), y) in series.iter_mut().zip(DETECTORS).zip((63..).step_by(35))
        {
            let width = if name == "v2" { 4 } else { 3 };
            let style = color.stroke_width(width);
            let mut count = sample.times.len().to_string();
            if sample.times.is_empty() {
                count = "sem pares".into();
            } else {
                chart.draw_series(LineSeries::new(stairs(&mut sample.times, end)?, style))?;
            }
            table.draw(&PathElement::new([(16, y - 18), (550, y - 18)], GRID))?;
            table.draw(&PathElement::new([(22, y), (48, y)], style))?;
            label(&table, name, (60, y), 18, INK, HPos::Left)?;
            for (value, x) in [
                (count, 265),
                (sample.missed.to_string(), 395),
                (sample.spurious.to_string(), 548),
            ] {
                label(&table, &value, (x, y), 18, INK, HPos::Right)?;
            }
        }
    }
    Ok(canvas.present()?)
}

#[derive(Deserialize)]
struct Combination {
    t_on_ms: u64,
    t_off_ms: u64,
    accuracy: f64,
}

/// Render one labeled cell per combination of entry and exit thresholds.
///
/// # Errors
/// Returns an error on invalid CSV, duplicate or missing combinations, or I/O failure.
pub fn sweep(sweep_csv: &Path, svg: &Path) -> FigureResult<()> {
    let output = draw_sweep(fs::File::open(sweep_csv)?)?;
    Ok(fs::write(svg, output)?)
}

fn seconds(ms: u64) -> String {
    let value = format!("{},{:03}", ms / 1000, ms % 1000);
    format!("{} s", value.trim_end_matches('0').trim_end_matches(','))
}

fn draw_sweep(csv: impl Read) -> FigureResult<String> {
    let (mut columns, mut rows) = (BTreeSet::new(), BTreeSet::new());
    let mut cells = BTreeMap::new();
    let (mut min, mut max) = (1.0_f64, 0.0_f64);
    for row in csv::Reader::from_reader(csv).deserialize::<Combination>() {
        let Combination {
            t_on_ms: on,
            t_off_ms: off,
            accuracy,
        } = row?;
        if !(0.0..=1.0).contains(&accuracy) {
            return Err("Acurácia fora do intervalo [0, 1]".into());
        }
        if cells.insert((on, off), accuracy).is_some() {
            return Err("Combinação repetida em sweep.csv".into());
        }
        columns.insert(on);
        rows.insert(off);
        min = min.min(accuracy);
        max = max.max(accuracy);
    }
    if cells.is_empty() || cells.len() != rows.len() * columns.len() {
        return Err("Grade de sensibilidade incompleta".into());
    }
    let mut output = String::new();
    let width = (200 + 160 * u32::try_from(columns.len())?).max(840);
    let height = 215 + 88 * u32::try_from(rows.len())?;
    {
        let canvas = SVGBackend::with_string(&mut output, (width, height)).into_drawing_area();
        canvas.fill(&WHITE)?;
        label(
            &canvas,
            "Acurácia da v2 por tempo de confirmação",
            (30, 36),
            29,
            INK,
            HPos::Left,
        )?;
        label(
            &canvas,
            "Tons mais escuros indicam maior acurácia dentro da grade avaliada.",
            (30, 72),
            18,
            MUTED,
            HPos::Left,
        )?;
        label(&canvas, "Entrada (T_on)", (166, 118), 20, INK, HPos::Left)?;
        label(&canvas, "Saída (T_off)", (30, 160), 18, INK, HPos::Left)?;

        let grid = canvas.margin(185, 30, 162, 38);
        let areas = grid.split_evenly((rows.len(), columns.len()));
        for ((on, off), area) in rows
            .iter()
            .flat_map(|off| columns.iter().map(move |on| (*on, *off)))
            .zip(areas)
        {
            let (x, y) = area.get_base_pixel();
            let (w, h) = area.dim_in_pixel();
            let center_x = x + i32::try_from(w / 2)?;
            let center_y = y + i32::try_from(h / 2)?;
            if Some(&off) == rows.first() {
                label(
                    &canvas,
                    &seconds(on),
                    (center_x, 160),
                    19,
                    MUTED,
                    HPos::Center,
                )?;
            }
            if Some(&on) == columns.first() {
                label(
                    &canvas,
                    &seconds(off),
                    (132, center_y),
                    19,
                    MUTED,
                    HPos::Right,
                )?;
            }
            let accuracy = cells[&(on, off)];
            let level = if max > min {
                (accuracy - min) / (max - min)
            } else {
                0.0
            };
            let color = HSLColor(0.52, 0.64, 0.94 - level * 0.72);
            area.margin(2, 2, 2, 2).fill(&color)?;
            let ink = if level > 0.72 { WHITE } else { INK };
            let value = format!("{:.2}%", accuracy * 100.0).replace('.', ",");
            label(&canvas, &value, (center_x, center_y), 23, ink, HPos::Center)?;
        }
        canvas.present()?;
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENTS: &str =
        "scenario,seed,detector,direction,status,truth_ms,detected_ms,latency_ms\n";

    #[test]
    fn cdf_uses_individual_matches() {
        let csv = format!(
            "{EVENTS}\
            a,1,v2,entry,matched,0,100,100\n\
            b,1,v2,entry,matched,0,0,0\n\
            a,2,v2,entry,matched,100,400,300\n\
            b,2,v2,entry,matched,0,100,100\n\
            a,3,v2,entry,missed,0,,\n\
            a,3,v2,entry,false,,100,\n\
            a,3,v1-a,exit,missed,0,,\n"
        );
        let [mut entries, exits] = read_events(csv.as_bytes()).unwrap();
        assert_eq!((entries[4].missed, entries[4].spurious), (1, 1));
        assert_eq!(exits[0].missed, 1);
        assert_eq!(
            stairs(&mut entries[4].times, 500).unwrap(),
            [
                (0, 0.0),
                (0, 0.25),
                (100, 0.25),
                (100, 0.75),
                (300, 0.75),
                (300, 1.0),
                (500, 1.0)
            ]
        );
    }

    #[test]
    fn empty_series_have_no_curve() {
        let mut data = read_events(EVENTS.as_bytes()).unwrap();
        assert_eq!(stairs(&mut data[0][0].times, 500).unwrap(), []);
        let mut svg = String::new();
        draw_latency(&mut data, &mut svg).unwrap();
        assert_eq!(svg.matches("sem pares").count(), 10);
    }

    #[test]
    fn positive_delays_start_with_a_zero_plateau() {
        assert_eq!(
            stairs(&mut [200], 500).unwrap(),
            [(0, 0.0), (200, 0.0), (200, 1.0), (500, 1.0)]
        );
    }

    #[test]
    fn missing_latency_is_not_a_zero() {
        let csv = format!("{EVENTS}a,1,v2,entry,matched,0,0,\n");
        assert!(read_events(csv.as_bytes()).is_err());
    }

    #[test]
    fn constant_accuracy_is_rendered() {
        let csv = "t_on_ms,t_off_ms,accuracy,f1,false_transitions,entry_p50_ms,exit_p50_ms\n\
                   5000,30000,0.9825,0.95,2,5000,30000\n";
        let svg = draw_sweep(csv.as_bytes()).unwrap();
        assert!(svg.contains("98,25%"));
        assert!(!svg.contains("NaN"));
    }

    #[test]
    fn sweep_grid_must_be_complete_and_unique() {
        let header = "t_on_ms,t_off_ms,accuracy\n";
        for rows in [
            "",
            "1000,10000,0.90\n1000,10000,0.99\n",
            "1000,10000,0.90\n2000,20000,0.99\n",
            "1000,10000,NaN\n",
        ] {
            assert!(draw_sweep(format!("{header}{rows}").as_bytes()).is_err());
        }
    }
}
