export type Role = 'demo' | 'enfermagem' | 'gestao'
export type Session = { role: Role; actor: string; cleaning_ms: number }
export type State =
  'Available' | 'Reserved' | 'Occupied' | 'OccupiedAbsent' | 'CleaningPending' | 'Cleaning' | 'Blocked'
export type Telemetry = {
  ts: number
  seq: number
  occupied: boolean
  vacancy_confirmed: boolean
  decision_ts: number | null
  score: number | null
  evidence_ms: number
  pressure: (number | null)[]
  radar: { presence: boolean; moving: boolean } | null
  health: string[]
  degraded: boolean
  dropped: number
}
export type Bed = {
  bed: string
  state: State
  observation: 'Vacant' | 'Occupied' | 'Unknown'
  since: number
  online: boolean
  seq: number
  telemetry: Telemetry | null
}
export type NodeInfo = {
  bed: string
  pose: string
  pose_since: number
  nurse: boolean
  nurse_since: number
  connected: boolean
  pending: number
  faults: Record<string, string>
}
export type Demo = { beds: NodeInfo[]; links: Record<string, boolean> }
export type EventRow = {
  bed: string
  kind: string
  ts: number
  seq: number | null
  data: Record<string, any>
}
