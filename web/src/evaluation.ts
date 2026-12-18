import snapshot from './generated.json'
import { icon } from './ui'

type Group = (typeof snapshot.groups)[number]
type Detector = Group['rows'][number]
type Direction = 'entry' | 'exit'

const names: Record<string, string> = {
  '01-admissao-alta': 'Admissão e alta',
  '02-reposicionamento': 'Reposicionamento',
  '03-sentar-borda': 'Sentar na borda',
  '04-enfermeiro-apoiado': 'Enfermeiro apoiado',
  '05-banheiro': 'Ida ao banheiro',
  '06-decubito-lateral': 'Decúbito lateral',
  '07-falha-canal': 'Falha de canal',
  '08-falha-radar': 'Falha do radar',
  '09-turno-12h': 'Turno de 12 horas',
}
const descriptions = [
  'Cabeceira esquerda',
  'Cabeceira direita',
  'Pés à esquerda',
  'Pés à direita',
  'Fusão de sensores',
]
const colors = ['#844cca', '#008478', '#d44c5b', '#b86b09', '#245eea']
const integer = new Intl.NumberFormat('pt-BR')
const percent = new Intl.NumberFormat('pt-BR', { style: 'percent', minimumFractionDigits: 2 })
const decimal = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 3 })
const count = (n: number) => integer.format(n)
const id = (row: Detector) => row.id.replace(/-[a-d]$/, (match) => match.toUpperCase())
const samples = (row: Detector) => row.tp + row.tn + row.fp + row.fn
let scenario = 0
let selected = 4

function comparison(group: Group) {
  const rows = group.rows
    .map((row, index) => {
      const accuracy = (row.tp + row.tn) / samples(row) || 0
      const f1 = (2 * row.tp) / (2 * row.tp + row.fp + row.fn) || 0
      return `<tr class="${index === selected ? 'ev-current' : ''}">
      <th scope="row"><button type="button" data-detector="${index}" aria-pressed="${index === selected}" title="${descriptions[index]}">
        <i style="background:${colors[index]}"></i>${id(row)}<small>${descriptions[index]}</small>
      </button></th>
      <td><span class="ev-bar"><span style="width:${accuracy * 100}%;background:${colors[index]}"></span></span>${percent.format(accuracy)}</td>
      <td>${percent.format(f1)}</td>
      <td>${count(row.entry.missed + row.exit.missed)}</td>
      <td>${count(row.entry.false + row.exit.false)}</td>
    </tr>`
    })
    .join('')
  return `<section class="panel ev-comparison">
    <h2>Comparação de detectores</h2>
    <div class="ev-scroll"><table aria-label="Métricas por detector">
      <thead><tr><th>Detector</th><th>Acurácia</th><th>F1</th><th>Perdidas</th><th>Falsas</th></tr></thead>
      <tbody>${rows}</tbody>
    </table></div>
    <p>Selecione um detector para detalhar a matriz e as latências.</p>
  </section>`
}

function matrix(row: Detector) {
  const cell = (value: number, label: string, correct: boolean) =>
    `<td class="${correct ? 'ev-hit' : 'ev-error'}"><strong>${count(value)}</strong>${label}</td>`
  return `<section class="panel ev-matrix">
    <div class="ev-title"><h2>Matriz de confusão</h2><b>${id(row)} · ${descriptions[selected]}</b></div>
    <table aria-label="Matriz de confusão de ${id(row)}, linhas reais e colunas detectadas">
      <thead><tr><th>Real ↓</th><th>Detectou ocupado</th><th>Detectou livre</th></tr></thead>
      <tbody>
        <tr><th scope="row">Ocupado</th>${cell(row.tp, 'Verdadeiros positivos', true)}${cell(row.fn, 'Falsos negativos', false)}</tr>
        <tr><th scope="row">Livre</th>${cell(row.fp, 'Falsos positivos', false)}${cell(row.tn, 'Verdadeiros negativos', true)}</tr>
      </tbody>
    </table>
    <p>${count(samples(row))} amostras · Ocupação é a classe positiva.</p>
  </section>`
}

// Equal latencies form a single jump. The 60 s limit is the matching window.
function curve(sorted: number[]) {
  if (!sorted.length) return ''
  let path = 'M46 140'
  for (let i = 0; i < sorted.length; i++) {
    if (sorted[i] === sorted[i + 1]) continue
    const x = 46 + (408 * sorted[i]) / 60000
    const y = 140 - (128 * (i + 1)) / sorted.length
    path += `H${x.toFixed(2)}V${y.toFixed(2)}`
  }
  return path + 'H454'
}

function chart(group: Group, direction: Direction) {
  const title = direction === 'entry' ? 'Entrada' : 'Saída'
  const row = group.rows[selected]
  const stats = row[direction]
  const percentile = (p: number) =>
    stats.matched ? `${decimal.format(stats.latency[Math.ceil(stats.matched * p) - 1] / 1000)} s` : '—'

  // Coincident curves share a legend entry so none are hidden behind another line.
  const traces = new Map<string, number[]>()
  group.rows.forEach((detector, index) => {
    const path = curve(detector[direction].latency)
    if (!path) return
    if (!traces.has(path)) traces.set(path, [])
    traces.get(path)!.push(index)
  })
  const lines = [...traces].map(([path, indices]) => {
    const active = indices.includes(selected)
    const color = colors[active ? selected : indices[0]]
    const label = indices.map((i) => id(group.rows[i])).join(' / ')
    return {
      active,
      legend: `<span><i style="background:${color}"></i>${label}</span>`,
      svg: `<path d="${path}" stroke="${color}" stroke-width="${active ? 3 : 2}" fill="none"><title>${label}</title></path>`,
    }
  })
  const graph = lines.length
    ? `<svg role="img" aria-label="Distribuição acumulada de latência de ${title.toLowerCase()}, em segundos" viewBox="0 0 476 172">
    ${[0, 25, 50, 75, 100].map((p) => `<g transform="translate(0 ${140 - 1.28 * p})"><line x1="46" x2="454"/><text x="37" y="4" text-anchor="end">${p}%</text></g>`).join('')}
    ${[0, 10, 20, 30, 40, 50, 60].map((s) => `<g transform="translate(${46 + 6.8 * s} 0)"><line y1="12" y2="140"/><text y="161" text-anchor="middle">${s} s</text></g>`).join('')}
    ${[...lines]
      .sort((a, b) => Number(a.active) - Number(b.active))
      .map((line) => line.svg)
      .join('')}
    </svg><div class="ev-legend">${lines.map((line) => line.legend).join('')}</div>`
    : '<p class="ev-empty">Sem eventos pareados neste cenário.</p>'
  return `<section class="panel ev-chart">
    <div class="ev-title"><h3>${title}</h3><span>p50 <strong>${percentile(0.5)}</strong> · p95 <strong>${percentile(0.95)}</strong></span></div>
    ${graph}
    <p><b>${id(row)}</b> ${count(stats.matched)} pares · ${count(stats.missed)} perdidas · ${count(stats.false)} falsas</p>
  </section>`
}

function results() {
  const group = snapshot.groups[scenario]
  return `<div class="ev-top">${comparison(group)}${matrix(group.rows[selected])}</div>
    <div class="ev-subhead"><h2>Latência de detecção</h2>
      <p>Distribuição acumulada (CDF) dos eventos pareados em até 60 segundos.</p></div>
    <div class="ev-plots">${chart(group, 'entry')}${chart(group, 'exit')}</div>
    <p class="ev-note">Na v1, cada posição do sensor de pressão é uma hipótese. A v2 combina quatro sensores e radar. Os dados vêm de simulação, sem validação em colchão real.</p>`
}

export function evaluation(canDemo: boolean): string {
  const { groups, seeds } = snapshot
  return `<div class="ev">
    <div class="page-head">
      <div><h1>Avaliação</h1><p>Experimento offline · ${groups.length - 1} cenários · ${seeds} sementes · ${count(groups[0].runs)} execuções</p></div>
      ${canDemo ? `<button type="button" class="btn primary" data-do="scenario">${icon('play')}Executar cenário ao vivo</button>` : ''}
    </div>
    <label class="ev-filter">Cenário
      <select data-eval-scenario>${groups.map((g, i) => `<option value="${i}" ${i === scenario ? 'selected' : ''}>${i === 0 ? 'Todos os cenários' : (names[g.scenario] ?? 'Cenário ' + i)}</option>`).join('')}</select>
    </label>
    <div class="ev-results">${results()}</div>
  </div>`
}

if (typeof document !== 'undefined') {
  document.addEventListener('change', (event) => {
    const target = event.target
    if (!(target instanceof HTMLSelectElement) || !target.matches('.ev [data-eval-scenario]')) return
    scenario = Number(target.value)
    target.closest('.ev')!.querySelector('.ev-results')!.innerHTML = results()
  })
  document.addEventListener('click', (event) => {
    if (!(event.target instanceof Element)) return
    const button = event.target.closest<HTMLButtonElement>('.ev [data-detector]')
    if (!button) return
    selected = Number(button.dataset.detector)
    const container = button.closest('.ev-results')!
    container.innerHTML = results()
    container
      .querySelector<HTMLButtonElement>(`[data-detector="${selected}"]`)
      ?.focus({ preventScroll: true })
  })
}
