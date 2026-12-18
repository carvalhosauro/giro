// Compile the offline report into a compact snapshot. The browser never reads the raw CSVs.
import { readFileSync, writeFileSync } from 'node:fs'

function* records(file: string) {
  const csv = readFileSync(new URL(`../results/${file}.csv`, import.meta.url), 'utf8')
  // Scenario names can contain commas, quotes and newlines.
  const field = /(?:"((?:[^"]|"")*)"|([^",\r\n]*))(,|\r?\n|$)/y
  let headers: string[] = []
  let row: string[] = []
  while (field.lastIndex < csv.length) {
    const match = field.exec(csv)
    if (!match) throw new Error(`CSV inválido em ${file}.csv`)
    row.push(match[1]?.replaceAll('""', '"') ?? match[2])
    if (match[3] === ',') continue
    if (!headers.length) headers = row
    else {
      if (row.length !== headers.length) throw new Error(`Linha incompleta em ${file}.csv`)
      yield Object.fromEntries(headers.map((key, i) => [key, row[i]]))
    }
    row = []
  }
}

const detectors = ['v1-a', 'v1-b', 'v1-c', 'v1-d', 'v2']
const directions = ['entry', 'exit'] as const
const events = () => ({ missed: 0, false: 0, matched: 0, latency: [] as number[] })
const group = (scenario: string) => ({
  scenario,
  runs: 0,
  rows: detectors.map((id) => ({ id, tp: 0, tn: 0, fp: 0, fn: 0, entry: events(), exit: events() })),
})
const total = group('')
const scenarios = new Map<string, ReturnType<typeof group>>()
const seeds = new Set<string>()
const counts = ['tp', 'tn', 'fp', 'fn'] as const

function number(value: string) {
  if (!/^\d+$/.test(value)) throw new Error(`Contagem ou latência inválida: ${value}`)
  return Number(value)
}

for (const run of records('runs')) {
  if (!scenarios.has(run.scenario)) scenarios.set(run.scenario, group(run.scenario))
  seeds.add(run.seed)
  for (const item of [total, scenarios.get(run.scenario)!]) {
    const row = item.rows[detectors.indexOf(run.detector)]
    if (!row) throw new Error(`Detector desconhecido: ${run.detector}`)
    item.runs++
    for (const key of counts) row[key] += number(run[key])
    for (const dir of directions) {
      const prefix = dir === 'entry' ? 'entries' : 'exits'
      for (const key of ['matched', 'missed', 'false'] as const) {
        row[dir][key] += number(run[`${prefix}_${key}`])
      }
    }
  }
}

for (const event of records('events')) {
  if (event.status !== 'matched') continue
  const ms = number(event.latency_ms)
  const index = detectors.indexOf(event.detector)
  const direction = event.direction
  if (direction !== 'entry' && direction !== 'exit') throw new Error('Direção inválida')
  for (const item of [total, scenarios.get(event.scenario)!]) {
    item.rows[index][direction].latency.push(ms)
  }
}

const groups = [total, ...scenarios.values()]
if (!total.runs) throw new Error('Nenhuma execução de avaliação encontrada')
for (const item of groups) {
  for (const row of item.rows) {
    for (const dir of directions) {
      const { matched, latency } = row[dir]
      if (matched !== latency.length)
        throw new Error(`Eventos inconsistentes: ${item.scenario} ${row.id} ${dir}`)
      latency.sort((a, b) => a - b)
    }
  }
}

writeFileSync(new URL('src/generated.json', import.meta.url), JSON.stringify({ seeds: seeds.size, groups }))
