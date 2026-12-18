#!/usr/bin/env python3
"""Independently check Giro's published 10 Hz experiment. No detector ranking required."""

import argparse
import csv
import re
import shutil
import sys
import tempfile
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from itertools import groupby, pairwise, product
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DETECTORS = ("v1-a", "v1-b", "v1-c", "v1-d", "v2")
DIRECTIONS = ("entry", "exit")
RUN = ("scenario,seed,detector,tp,fp,tn,fn,accuracy,f1,entries_matched,entries_missed,"
       "entries_false,exits_matched,exits_missed,exits_false,entry_p50_ms,entry_p95_ms,"
       "exit_p50_ms,exit_p95_ms")
EVENT = "scenario,seed,detector,direction,status,truth_ms,detected_ms,latency_ms"
SWEEP = "t_on_ms,t_off_ms,accuracy,f1,false_transitions,entry_p50_ms,exit_p50_ms"
STEP_MS = 100
WINDOW_MS = 60_000


def check(condition, message):
    if not condition:
        raise ValueError(message)


def rows(path, header):
    with path.open(encoding="utf-8", newline="") as stream:
        reader = csv.reader(stream, strict=True)
        fields = header.split(",")
        check(next(reader, []) == fields, f"{path.name}: cabeçalho inválido")
        for line in reader:
            check(len(line) == len(fields), f"{path.name}:{reader.line_num}: linha incompleta")
            yield line


def quantiles(times):
    """Find the first time at which the empirical CDF reaches 50% and 95%."""
    if not times:
        return "", ""
    histogram = Counter(times)
    cumulative = 0
    median = None
    for ms, count in sorted(histogram.items()):
        cumulative += count
        if median is None and 100 * cumulative >= 50 * len(times):
            median = ms
        if 100 * cumulative >= 95 * len(times):
            return str(median), str(ms)


class Stats:
    def __init__(self):
        self.matrix = Counter()
        self.events = Counter()
        self.latencies = defaultdict(list)

    def add(self, other):
        self.matrix.update(other.matrix)
        self.events.update(other.events)
        for direction in DIRECTIONS:
            self.latencies[direction].extend(other.latencies[direction])

    def ratios(self):
        tp, fp, tn, fn = (self.matrix[k] for k in ("tp", "fp", "tn", "fn"))
        return f"{(tp + tn) / (tp + fp + tn + fn):.4f}", f"{2 * tp / (2 * tp + fp + fn or 1):.4f}"

    def counts(self, direction):
        return [str(self.events[direction, status]) for status in ("matched", "missed", "false")]

    def run_fields(self):
        return [*(str(self.matrix[k]) for k in ("tp", "fp", "tn", "fn")), *self.ratios(),
                *self.counts("entry"), *self.counts("exit"),
                *quantiles(self.latencies["entry"]), *quantiles(self.latencies["exit"])]

    def summary(self, scenario, detector):
        fields = [scenario, detector, *self.ratios()]
        for direction in DIRECTIONS:
            times = self.latencies[direction]
            fields.extend([" / ".join(self.counts(direction)),
                           " / ".join(quantiles(times)) if times else "—"])
        return "| " + " | ".join(fields) + " |"


def replay(records, samples, key):
    """Reconstruct both binary traces from their edges, without resimulating sensors."""
    truth, detected = {}, {}
    stats = Stats()
    end = samples * STEP_MS
    for _, _, _, direction, status, t, d, delay in records:
        check(direction in DIRECTIONS, f"{key}: direção inválida")
        if status == "matched":
            check(t and d and delay and 0 <= int(d) - int(t) == int(delay) <= WINDOW_MS,
                  f"{key}: latência inválida")
            stats.latencies[direction].append(int(delay))
        elif status == "missed":
            check(t and not d and not delay, f"{key}: perda inválida")
        else:
            check(status == "false" and d and not t and not delay, f"{key}: detecção falsa inválida")
        stats.events[direction, status] += 1
        if t:
            check(int(t) not in truth, f"{key}: transição real repetida")
            truth[int(t)] = direction
        if d:
            check(int(d) not in detected, f"{key}: detecção repetida")
            detected[int(d)] = (direction, int(t) if t else None)

    actual = predicted = False
    pending = None
    edges = truth.keys() | detected.keys()
    check(all(0 <= t < end and t % STEP_MS == 0 for t in edges), f"{key}: instante inválido")
    for now, until in pairwise(sorted(edges | {0, end})):
        if now in truth:
            check(truth[now] == ("exit" if actual else "entry"), f"{key}: sequência real inválida em {now} ms")
            actual = not actual
            pending = now
        if now in detected:
            direction, claimed = detected[now]
            check(direction == ("exit" if predicted else "entry"), f"{key}: sequência detectada inválida em {now} ms")
            predicted = not predicted
            if predicted == actual and pending is not None and now - pending <= WINDOW_MS:
                check(claimed == pending, f"{key}: primeiro pareamento incorreto em {now} ms")
                pending = None
            else:
                check(claimed is None, f"{key}: pareamento fora do episódio em {now} ms")
        # Both states are constant over the half-open interval [now, until).
        cell = (("tn", "fp"), ("fn", "tp"))[actual][predicted]
        stats.matrix[cell] += (until - now) // STEP_MS
    return stats, truth


def check_cdf(path, groups):
    # The regenerated SVG is diffed separately. Check its reported sample sizes here.
    labels = [(node.text or "").strip() for node in ET.parse(path).iterfind(".//{*}text")]
    for direction, title in zip(DIRECTIONS, ("Entrada", "Saída")):
        start = labels.index("Falsas", labels.index(title)) + 1
        for detector in DETECTORS:
            matched, missed, false = groups["Total", detector].counts(direction)
            expected = [detector, "sem pares" if matched == "0" else matched, missed, false]
            check(labels[start:start + 4] == expected, f"CDF: contagens divergentes em {detector} {direction}")
            start += 4


def check_sweep(path, command, baseline):
    if "--skip-sweep" in command:
        return
    axes = re.findall(r"--t-(?:on|off) ([0-9,]+)", command)
    check(len(axes) == 2, "summary.md: grade de sensibilidade ausente")
    remaining = set(product(*(axis.split(",") for axis in axes)))
    for on, off, acc, f1, false, entry, exit_ in rows(path, SWEEP):
        check((on, off) in remaining, f"sweep.csv: combinação inesperada ou repetida {on}/{off}")
        remaining.remove((on, off))
        check(0 <= float(acc) <= 1 and 0 <= float(f1) <= 1 and int(false) >= 0,
              f"sweep.csv: métricas inválidas em {on}/{off}")
        if (on, off) == ("5000", "30000"):
            spurious = sum(baseline.events[d, "false"] for d in DIRECTIONS)
            medians = [quantiles(baseline.latencies[d])[0] for d in DIRECTIONS]
            check([acc, f1, false, entry, exit_] == [*baseline.ratios(), str(spurious), *medians],
                  "sweep.csv: configuração padrão diverge do total da v2")
    check(not remaining, "sweep.csv: grade incompleta")


def validate(folder):
    report = (folder / "summary.md").read_text(encoding="utf-8")
    command = next((s for s in report.splitlines() if s.startswith("cargo run ")), "")
    seeds = re.search(r"--seeds (\d+)", command)
    check(seeds and int(seeds[1]) > 0, "summary.md: número de sementes inválido")
    scenarios = sorted(p.stem for p in (ROOT / "scenarios").glob("*.toml"))
    runs = {}
    for row in rows(folder / "runs.csv", RUN):
        key = tuple(row[:3])
        check(key not in runs, f"runs.csv: execução repetida {key}")
        runs[key] = row[3:]
    check(len(runs) == len(scenarios) * int(seeds[1]) * len(DETECTORS),
          "runs.csv: faltam execuções ou há combinações inesperadas")
    expected = set(product(scenarios, map(str, range(int(seeds[1]))), DETECTORS))
    check(runs and runs.keys() == expected, "runs.csv: faltam execuções ou há combinações inesperadas")

    groups = defaultdict(Stats)
    traces = {}
    count = 0
    for key, records in groupby(rows(folder / "events.csv", EVENT), lambda row: tuple(row[:3])):
        check(key in runs, f"events.csv: grupo inesperado ou repetido {key}")
        fields = runs.pop(key)
        samples = sum(map(int, fields[:4]))
        check(samples > 0, f"{key}: execução sem amostras")
        stats, truth = replay(records, samples, key)
        scenario, _, detector = key
        check(traces.setdefault(scenario, (samples, truth)) == (samples, truth),
              f"{key}: verdade de campo divergente")
        for column, value, actual in zip(RUN.split(",")[3:], fields, stats.run_fields(), strict=True):
            check(value == actual, f"{key}: {column} = {value!r}, esperado {actual!r}")
        groups[scenario, detector].add(stats)
        groups["Total", detector].add(stats)
        count += stats.events.total()
    check(not runs, f"events.csv: execuções ausentes ({len(runs)})")
    table = [line for line in report.splitlines() if line.startswith("| ")][1:]
    keys = product([*scenarios, "Total"], DETECTORS)
    check(table == [groups[key].summary(*key) for key in keys], "summary.md: tabela inconsistente")
    check_cdf(folder / "fig-latency.svg", groups)
    check_sweep(folder / "sweep.csv", command, groups["Total", "v2"])
    return len(expected), count


def self_test(source):
    """Corrupt one temporary copy at a time and require the independent check to fail."""
    with tempfile.TemporaryDirectory(prefix="giro-check-") as tmp:
        folder = Path(tmp)
        for name in ("summary.md", "runs.csv", "events.csv", "fig-latency.svg", "sweep.csv"):
            if (source / name).is_file():
                shutil.copyfile(source / name, folder / name)

        def reject(name, mutate, reason):
            path = folder / name
            original = path.read_text(encoding="utf-8")
            path.write_text(mutate(original), encoding="utf-8")
            try:
                validate(folder)
            except ValueError as error:
                check(reason in str(error), f"Falha inesperada ao testar {name}: {error}")
            else:
                raise ValueError(f"Alteração não detectada em {name}: {reason}")
            finally:
                path.write_text(original, encoding="utf-8")

        def change_first(column, value):
            def replace(text):
                header, first, rest = text.split("\n", 2)
                cells = first.split(",")
                cells[header.split(",").index(column)] = value
                return "\n".join([header, ",".join(cells), rest])
            return replace

        def omit_first(text):
            header, _, rest = text.split("\n", 2)
            return header + "\n" + rest

        def separate_pair(text):
            header, first, rest = text.split("\n", 2)
            prefix, times = first.split(",matched,")
            truth, detected, _ = times.split(",")
            return f"{header}\n{prefix},missed,{truth},,\n{prefix},false,,{detected},\n{rest}"

        reject("runs.csv", omit_first, "faltam execuções")
        reject("runs.csv", lambda text: text + text.splitlines()[1] + "\n", "repetida")
        for column in ("accuracy", "f1", "entries_matched", "entry_p95_ms"):
            reject("runs.csv", change_first(column, "-1"), column)
        reject("events.csv", omit_first, "sequência real inválida")
        reject("events.csv", separate_pair, "primeiro pareamento incorreto")
        reject("events.csv", change_first("latency_ms", ""), "latência inválida")
        reject("events.csv", change_first("status", "false"), "detecção falsa inválida")
        reject("summary.md", lambda text: text.replace("| Total |", "| Parcial |", 1), "tabela")
        reject("fig-latency.svg", lambda text: text.replace(">\nv1-a\n", ">\nv1-x\n", 1), "CDF")
        if (folder / "sweep.csv").exists():
            reject("sweep.csv", omit_first, "grade incompleta")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, nargs="?", default=ROOT / "results")
    parser.add_argument("--self-test", action="store_true", help="testar também cópias adulteradas")
    args = parser.parse_args()
    try:
        runs, events = validate(args.folder)
        print(f"OK  {runs} execuções, {events} eventos, matrizes, percentis e contagens da CDF")
        if args.self_test:
            self_test(args.folder)
            print("OK  Alterações nas cópias temporárias detectadas")
    except (OSError, ValueError, csv.Error, ET.ParseError) as error:
        sys.exit(f"Falha na avaliação: {error}")
