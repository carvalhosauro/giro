import type { Bed, EventRow, State } from './types'

export const esc = (s: unknown) =>
  String(s ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
export const states: Record<State, string> = {
  Available: 'Disponível',
  Occupied: 'Ocupado',
  OccupiedAbsent: 'Paciente ausente',
  Reserved: 'Reservado',
  CleaningPending: 'Aguardando limpeza',
  Cleaning: 'Em higienização',
  Blocked: 'Bloqueado',
}
export const poses: Record<string, string> = {
  empty: 'Fora do leito',
  lying_center: 'Deitado ao centro',
  lying_left: 'Deitado à esquerda',
  lying_right: 'Deitado à direita',
  sitting_edge: 'Sentado na borda',
  repositioning: 'Reposicionando',
}
export const health: Record<string, string> = {
  Ok: 'Normal',
  Stuck: 'Travado',
  OutOfRange: 'Fora da faixa',
  Disagree: 'Divergente',
  Missing: 'Sem leitura',
}
export const observations = {
  Occupied: 'Presença confirmada',
  Vacant: 'Livre confirmado',
  Unknown: 'Sem confirmação',
}
export const commands: Record<string, string> = {
  reserve: 'Reservar',
  cancel: 'Cancelar reserva',
  discharge: 'Registrar alta',
  block: 'Bloquear',
  unblock: 'Desbloquear',
}
export const num = (id: string) => id.slice(-2)
export const time = (ts?: number | null) => (ts ? new Date(ts).toLocaleTimeString('pt-BR') : '—')
export const duration = (ms: number) => {
  const m = Math.floor(Math.max(0, ms) / 60000)
  if (!m) return Math.floor(Math.max(0, ms) / 1000) + ' s'
  return m < 60 ? m + ' min' : Math.floor(m / 60) + ' h ' + (m % 60) + ' min'
}
export const nodeHealth = (b: Bed) =>
  b.online && b.telemetry ? b.telemetry.health.filter((h) => h === 'Ok').length : 0
export const pill = (b: Bed) => `<span class="state ${b.state}">${states[b.state]}</span>`
export function setHTML(el: Element, html: string) {
  if (el.innerHTML !== html) el.innerHTML = html
}
const paths: Record<string, string> = {
  map: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  clean: 'M12 3c0 5-3 9-9 9 6 0 9 4 9 9 0-5 3-9 9-9-6 0-9-4-9-9ZM19 2v5m-2.5-2.5h5M4 17v4m-2-2h4',
  fault: 'M3 6h7m4 0h7M3 12h11m4 0h3M3 18h3m4 0h11M10 4h4v4h-4zM14 10h4v4h-4zM6 16h4v4H6z',
  chart: 'M4 3v17h17M9 15v-4m5 4V5m5 10V8',
  arrow: 'M4 12h16m-6-6 6 6-6 6',
  back: 'M20 12H4m6-6-6 6 6 6',
  close: 'M6 6l12 12M6 18 18 6',
  right: 'M9 6l6 6-6 6',
  down: 'M6 9l6 6 6-6',
  clock: 'M12 7v5l3 2M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0',
  live: 'M2 12h5l3-8 4 16 3-8h5',
  wifi: 'M2 8q10-9 20 0M5 12q7-6 14 0M8.5 16q3.5-3 7 0M12 20h.1',
  lost: 'M2 2l20 20M2 8q1-1 3-2m4-2q7-1 13 4M5 12q2-2 4-2m6-1 4 3M8 16q4-3 8 0M12 20h.1',
  play: 'M6 4l14 8L6 20z',
  lock: 'M7 10V7a5 5 0 0 1 10 0v3M5 10h14v11H5zM12 14v3',
  eye: 'M2 12Q12-3 22 12 12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
  user: 'M5 21v-2c0-7 14-7 14 0v2M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0',
  logout: 'M10 4H4v16h6m-1-8h12m-5-5 5 5-5 5',
  bed: 'M2 5v15m0-4h20v4M2 8h6v5H2m6 0h14v-2q0-3-4-3H8',
  badge: 'M3 5h18v14H3zM3 10h18M7 15h3',
  alert: 'M12 3 2 21h20ZM12 10v4m0 3v.2',
  pulse: 'M3 12h4l3-7 4 14 3-7h4',
  list: 'M8 5h13M8 12h13M8 19h13M3 5h.4M3 12h.4M3 19h.4',
  reset: 'M3 4v6h6M3 10a9 9 0 1 1 1.5 7',
  help: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M9 9a3 3 0 1 1 4 2.8Q12 12 12 14M12 17h.1',
}
export const icon = (key: string, size = 18) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${paths[key]}"/></svg>`
export const brand = `<span class="brand"><svg width="36" height="36" viewBox="0 0 40 40" aria-hidden="true"><rect width="40" height="40" rx="12" fill="#245eea"/><path stroke="white" fill="none" stroke-width="4.3" stroke-linecap="round" stroke-linejoin="round" d="M28 12a11.5 11.5 0 1 0 3.5 9H21"/><path stroke="#75eece" stroke-linecap="round" stroke-width="3.4" d="M20 16v9m-4.5-4.5h9"/></svg>Giro</span>`

const alerts: Record<string, string> = {
  UnregisteredAdmission: 'Admissão sem reserva',
  PossibleUnregisteredDischarge: 'Possível alta não registrada',
  OccupancyDuringCleaning: 'Ocupação durante a higienização',
  OccupancyWhileUnavailable: 'Ocupação em leito indisponível',
  BadgeMismatch: 'O crachá é de outro profissional',
  CleaningBedOccupied: 'Leito ainda ocupado',
  CleaningObservationUnknown: 'Desocupação sem confirmação atual',
  InvalidBadgeState: 'Crachá fora da etapa de limpeza',
}
export function alertText(event: EventRow) {
  return (event.data.alerts || [])
    .map((a: string) =>
      a.startsWith('CleaningTooShort') ? 'Tempo mínimo de limpeza incompleto' : alerts[a] || 'Revisar evento',
    )
    .join(' · ')
}
export function describe(e: EventRow) {
  const names: Record<string, string> = {
    pose: poses[e.data.pose],
    nurse: 'Apoio da equipe',
    reboot: 'Reinício do nó',
    fault: 'Alteração de sensor',
    link: 'Conexão alterada',
    forge: 'Teste de permissão',
    replay: 'Teste de reenvio',
  }
  const badge: Record<string, string> = {
    started: 'Higienização iniciada',
    completed: 'Higienização concluída',
    refused: 'Crachá recusado',
  }
  switch (e.kind) {
    case 'command':
      return commands[e.data.action] || 'Comando'
    case 'demo':
      return names[e.data.action] || 'Simulação'
    case 'badge':
      return badge[e.data.result] || 'Leitura de crachá'
    case 'observation':
      return !e.data.valid
        ? 'Observação desconhecida'
        : e.data.occupied
          ? 'Presença confirmada'
          : 'Leito livre confirmado'
    case 'occupancy':
      return e.data.occupied ? 'Presença detectada' : 'Desocupação detectada'
    case 'replay':
      return 'Evento repetido ignorado'
    case 'tick':
      return 'Alerta de ausência'
    default:
      return 'Evento do servidor'
  }
}
