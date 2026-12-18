import type { Bed, Demo, EventRow } from './types'
import { esc, icon, poses, setHTML, states } from './ui'

const services = [
  [
    'internet',
    'Internet',
    'Simula a perda do acesso externo. A rede local continua ativa.',
    '<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/>',
  ],
  [
    'broker',
    'Broker MQTT',
    'Interrompe o tráfego entre todos os leitos e o servidor.',
    '<rect x="8" y="3" width="8" height="6" rx="1"/><path d="M12 9v4m-7 3v-3h14v3"/><rect x="2" y="16" width="6" height="5" rx="1"/><rect x="16" y="16" width="6" height="5" rx="1"/>',
  ],
  [
    'server',
    'Servidor local',
    'Corta apenas o acesso do servidor ao broker MQTT.',
    '<rect x="3" y="3" width="18" height="7" rx="2"/><rect x="3" y="14" width="18" height="7" rx="2"/><path d="M7 6.5h.1M7 17.5h.1"/>',
  ],
] as const

const kinds: Record<string, string> = {
  stuck: 'travado',
  missing: 'sem leitura',
  zero: 'zerado',
  noise: 'com ruído',
  out_of_range: 'fora da faixa',
}

function bedName(id: string): string {
  return id.replace(/^bed-/, 'Leito ')
}

function channel(id: string, kind: string | null): string {
  return `${id === 'radar' ? 'Radar' : id.toUpperCase()} ${kind ? (kinds[kind] ?? 'com falha') : 'restaurado'}`
}

function describe(row: EventRow): string {
  const data = row.data
  const who = row.bed === '*' ? '' : bedName(row.bed) + ' · '
  if (row.kind === 'reset') return 'Demonstração restaurada'
  switch (data.action) {
    case 'link': {
      const service = services.find(([key]) => key === data.link)
      return (service?.[1] ?? bedName(data.link)) + (data.enabled ? ' · Rede restaurada' : ' · Rede cortada')
    }
    case 'fault':
      return who + channel(data.target, data.kind)
    case 'pose':
      return who + (poses[data.pose] ?? 'Posição alterada')
    case 'nurse':
      return who + (data.enabled ? 'Apoio da enfermagem' : 'Apoio removido')
    case 'reboot':
      return who + 'Nó reiniciado'
    case 'restart_server':
      return 'Reinício do servidor solicitado'
    case 'badge':
      return who + 'Crachá aproximado'
    case 'replay':
      return who + 'Teste de replay'
    case 'forge':
      return who + 'Teste de falsificação'
    default:
      return who + 'Ação de demonstração'
  }
}

const dateTime = new Intl.DateTimeFormat('pt-BR', {
  day: '2-digit',
  month: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
})

function history(log: EventRow[]): string {
  const recent = log.filter((row) => row.kind === 'demo' || row.kind === 'reset').slice(0, 10)
  if (!recent.length) return '<li class="fx-empty">Nenhuma ação recente na demonstração.</li>'
  return recent
    .map(
      (row) => `<li>
    <strong>${esc(describe(row))}</strong>
    <span>${esc(row.data.actor || 'Sem identificação')}</span>
    <time datetime="${new Date(row.ts).toISOString()}">${dateTime.format(row.ts)}</time>
  </li>`,
    )
    .join('')
}

function connection(demo: Demo, id: string) {
  const blocked = id !== 'internet' && id !== 'broker' && demo.links.broker === false
  const enabled = demo.links[id]
  if (blocked) return { status: 'Sem broker', label: 'Sem broker', disabled: true, up: false }
  if (enabled === undefined) return { status: 'Indefinido', label: 'Aguardando', disabled: true, up: false }
  return {
    status: enabled ? 'Ativa' : 'Cortada',
    label: enabled ? 'Cortar rede' : 'Restaurar',
    disabled: false,
    up: enabled,
  }
}

function linkButton(demo: Demo, id: string, name: string): string {
  const link = connection(demo, id)
  return `<button type="button" class="btn fx-link" data-do="link" data-link="${esc(id)}"
    aria-label="${link.label} · ${esc(name)}" data-name="${esc(name)}"
    data-up="${link.up}" ${link.disabled ? 'disabled' : ''}>${link.label}</button>`
}

function status(label: string, up: boolean): string {
  return `<span class="fx-status" data-up="${up}">${label}</span>`
}

function serviceCards(demo: Demo): string {
  return services
    .map(([id, name, detail, icon]) => {
      const link = connection(demo, id)
      return `<article>
      <div class="fx-service-title">
        <svg viewBox="0 0 24 24" aria-hidden="true">${icon}</svg><h2>${name}</h2>
        <div data-fx-service="${id}">${status(link.status, link.up)}</div>
      </div>
      <p>${detail}</p>
      <div class="fx-service-actions">${linkButton(demo, id, name)}
        ${id === 'server' ? '<button class="btn" type="button" data-do="restart_server">Reiniciar servidor</button>' : ''}
      </div>
    </article>`
    })
    .join('')
}

function snapshot(bed: Bed, demo: Demo): string {
  const node = demo.beds.find((n) => n.bed === bed.bed)
  const pending = node?.pending ?? 0
  const faults = Object.entries(node?.faults ?? {}).map(([id, kind]) => channel(id, kind))
  const pose = node ? (poses[node.pose] ?? 'Posição desconhecida') : 'Sem dados da simulação'
  return `<div class="fx-info">
      ${status(bed.online ? 'Online' : 'Sem dados atuais', bed.online)}
      <span>${esc(states[bed.state])}</span>
      <span>${esc(pose)}${node?.nurse ? ' · Apoio da enfermagem' : ''}</span>
    </div>
    ${
      faults.length || pending
        ? `<div class="fx-notice">${esc(faults.join(' · '))}
      ${pending ? `<span>${pending} na fila</span>` : ''}</div>`
        : ''
    }`
}

function bedRow(bed: Bed, demo: Demo): string {
  const id = esc(bed.bed)
  const name = esc(bedName(bed.bed))
  const action = (key: string, label: string, hint: string) =>
    `<button class="btn" type="button" data-do="${key}" data-bed="${id}" title="${hint}" aria-label="${label} · ${name}">${label}</button>`
  return `<article class="fx-row" data-fx-bed="${id}">
    <a href="#leito/${id}">${name} <span aria-hidden="true">↗</span></a>
    <div class="fx-snapshot">${snapshot(bed, demo)}</div>
    <div class="fx-actions" role="group" aria-label="Controles do ${name}">
      ${action('pose', 'Paciente', 'Alterar a posição do paciente ou o apoio da enfermagem')}
      ${action('sensor', 'Sensores', 'Injetar ou remover falhas nos sensores')}
      ${linkButton(demo, bed.bed, bedName(bed.bed))}
      ${action('reboot', 'Reiniciar nó', 'Simular perda de energia e reinício do nó')}
      ${action('replay', 'Replay', 'Reenviar o último evento confirmado')}
      ${action('forge', 'Forjar', 'Testar a rejeição de uma mensagem forjada')}
    </div>
  </article>`
}

function summary(beds: Bed[]): string {
  return `${beds.filter((b) => b.online).length} de ${beds.length} online`
}

export function faults(beds: Bed[], demo: Demo, log: EventRow[]): string {
  return `<div class="fx-page">
    <header class="page-head">
      <div><h1>Painel de falhas</h1><p>As ações afetam todos os participantes da demonstração.</p></div>
      <button type="button" class="btn" data-do="reset">${icon('reset', 16)} Restaurar demonstração</button>
    </header>
    <section class="panel fx-services" aria-label="Conexões globais">${serviceCards(demo)}</section>
    <div class="fx-layout">
      <section class="panel fx-beds">
        <header><h2>Controles por leito</h2><span class="fx-total">${summary(beds)}</span></header>
        <div class="fx-list">${beds.map((b) => bedRow(b, demo)).join('')}</div>
      </section>
      <aside class="panel fx-history"><h2>Atividade recente</h2><ol>${history(log)}</ol></aside>
    </div>
  </div>`
}

// Only replace non-interactive fragments. Existing controls retain focus on updates.
export function updateFaults(root: HTMLElement, beds: Bed[], demo: Demo, log: EventRow[]): void {
  const page = root.querySelector('.fx-page')
  if (!page) return
  setHTML(page.querySelector('.fx-total')!, summary(beds))
  setHTML(page.querySelector('.fx-history ol')!, history(log))
  for (const [id] of services) {
    const link = connection(demo, id)
    setHTML(page.querySelector(`[data-fx-service="${id}"]`)!, status(link.status, link.up))
  }
  const list = page.querySelector('.fx-list')!
  const existing = new Map(
    Array.from(list.querySelectorAll<HTMLElement>('[data-fx-bed]'), (row) => [row.dataset.fxBed, row]),
  )
  for (const bed of beds) {
    const row = existing.get(bed.bed)
    if (row) {
      setHTML(row.querySelector('.fx-snapshot')!, snapshot(bed, demo))
      existing.delete(bed.bed)
    } else list.insertAdjacentHTML('beforeend', bedRow(bed, demo))
  }
  for (const row of existing.values()) row.remove()
  for (const button of page.querySelectorAll<HTMLButtonElement>('.fx-link')) {
    const link = connection(demo, button.dataset.link!)
    if (button.textContent !== link.label) {
      button.textContent = link.label
      button.setAttribute('aria-label', `${link.label} · ${button.dataset.name}`)
      button.dataset.up = String(link.up)
      button.disabled = link.disabled
    }
  }
}
