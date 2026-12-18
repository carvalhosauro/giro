import { expect, test } from 'bun:test'
import type { Bed, Session, NodeInfo, EventRow } from '../src/types'
import { bedArt } from '../src/bed-art'
import { cleaning } from '../src/cleaning'
import { evaluation } from '../src/evaluation'
import { layout, mapPage } from '../src/views'
import { alertText, esc } from '../src/ui'

const session: Session = { role: 'demo', actor: 'demo-1', cleaning_ms: 1200000 }
const b: Bed = {
  bed: 'bed-01',
  state: 'Cleaning',
  observation: 'Vacant',
  online: true,
  since: 100,
  seq: 4,
  telemetry: {
    ts: 123,
    seq: 4,
    occupied: false,
    vacancy_confirmed: true,
    decision_ts: null,
    score: 0.02,
    pressure: [1234, 23, 45, 72],
    radar: { moving: false, presence: false },
    health: ['Ok', 'Ok', 'Ok', 'Ok', 'Ok'],
    evidence_ms: 0,
    degraded: false,
    dropped: 0,
  },
}
const node: NodeInfo = {
  bed: b.bed,
  pose: 'lying_left',
  pose_since: 123,
  nurse: true,
  nurse_since: 123,
  connected: true,
  pending: 0,
  faults: { a: 'missing' },
}

test('a pose e a falha solicitada não substituem a telemetria', () => {
  const svg = bedArt(b, node)
  expect(svg).toContain('data-view="lying_left"')
  expect(svg).toContain('Pressão A, 1234 ADC')
  expect(svg).toContain('LED local, Livre')
  expect(svg).toContain('Radar, Sem presença')
  expect(svg.match(/data-part=/g)).toHaveLength(10)
  expect(svg.match(/tabindex="0"/g)).toHaveLength(10)
})
test('sem conexão, oculta as últimas leituras e mantém a silhueta simulada', () => {
  const svg = bedArt({ ...b, online: false }, node)
  expect(svg).not.toContain('1234 ADC')
  expect(svg).toContain('LED local, Sem sinal')
  expect(svg).toContain('data-view="lying_left"')
})
test('controles restritos por perfil', () => {
  expect(layout(session)).toContain('#falhas')
  for (const role of ['gestao', 'enfermagem'] as const) {
    const user = { ...session, role }
    expect(layout(user)).not.toContain('#falhas')
    expect(mapPage(role)).not.toContain('data-do="scenario"')
    expect(cleaning([b], [], user).includes('data-do="badge"')).toBe(role === 'enfermagem')
  }
})
test('histórico identifica recusa, responsável e nova tentativa', () => {
  const event: EventRow = {
    bed: b.bed,
    seq: 4,
    kind: 'badge',
    ts: 102,
    data: { result: 'refused', responsible: 123, staff: 321, started_at: 100, alerts: ['BadgeMismatch'] },
  }
  const html = cleaning([b], [event], session)
  expect(html).toContain('#123')
  expect(html).toContain('#321')
  expect(html).toContain('Recusada')
  expect(html).toContain(alertText(event))
  expect(html).toContain('Aproxime o mesmo crachá')
  expect(esc('<svg onload="x">')).toBe('&lt;svg onload=&quot;x&quot;&gt;')
})
test('comparação contempla quatro posições hipotéticas e as duas distribuições', () => {
  const html = evaluation(true)
  for (const name of ['v1-A', 'v1-B', 'v1-C', 'v1-D', 'v2', 'Entrada', 'Saída']) expect(html).toContain(name)
  expect(html).toContain('data-do="scenario"')
  expect(evaluation(false)).not.toContain('data-do="scenario"')
})
