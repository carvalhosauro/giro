import type { Bed, EventRow, NodeInfo, Role, Session } from './types'
import {
  alertText,
  brand,
  commands,
  describe,
  duration,
  esc,
  health,
  icon,
  nodeHealth,
  num,
  observations,
  pill,
  poses,
  setHTML,
  states,
  time,
} from './ui'
import { bedArt, updateArt } from './bed-art'
import { illustration } from './illustration'

export const roles = { demo: 'Demonstração', enfermagem: 'Enfermagem', gestao: 'Gestão' }
export function loginPage() {
  return `<div class="login">
    <div class="signin"><div>${brand}
      <h1>Acesse o painel</h1><p>Monitoramento de leitos de UTI</p>
      <form id="login">
        <label>Perfil de acesso<span class="field">${icon('user')}
          <select name="role">${Object.entries(roles)
            .map(([value, label]) => `<option value="${value}">${label}</option>`)
            .join('')}</select>${icon('down')}</span></label>
        <label>Senha<span class="field">${icon('lock')}<input type="password" name="password" required placeholder="Digite sua senha" autocomplete="current-password">
          <button type="button" aria-label="Mostrar senha" data-do="eye">${icon('eye', 20)}</button></span></label>
        <p id="error" role="alert"></p>
        <button class="btn primary">Entrar no painel ${icon('arrow', 20)}</button>
      </form>
      <div class="note">${icon('lock', 15)} Acesso restrito ao ambiente virtual</div>
    </div></div>
    <aside><div class="scene">${illustration(true)}</div>
      <div class="intro"><span class="eyebrow">GIRO &nbsp; / &nbsp; UTI VIRTUAL</span><h2>Do sensor ao leito</h2>
      <p>Acompanhe a ocupação, a leitura dos sensores e a higienização em tempo real.</p></div>
    </aside>
  </div>`
}

export function layout(s: Session) {
  const menu = [
    ['mapa', 'map', 'Mapa de leitos'],
    ['higienizacao', 'clean', 'Higienização'],
    ['falhas', 'fault', 'Falhas'],
    ['avaliacao', 'chart', 'Avaliação'],
  ]
  return `<header class="top"><div class="bar">
    <a href="#mapa" aria-label="Giro, mapa de leitos">${brand}</a>
    <nav>${menu
      .filter(([id]) => s.role === 'demo' || id !== 'falhas')
      .map(([id, key, label]) => `<a href="#${id}">${icon(key)}${label}</a>`)
      .join('')}</nav>
    <div class="access"><span id="connection">Conectando</span><button data-do="account" title="Minha sessão" class="profile"><b>${roles[s.role][0]}</b><span>${roles[s.role]}</span>${icon('down', 15)}</button></div>
  </div></header><main></main>`
}

const filters: Record<string, string> = {
  all: 'Todos',
  Available: 'Disponíveis',
  Occupied: 'Ocupados',
  Reserved: 'Reservados',
  Cleaning: 'Higienização',
  Blocked: 'Bloqueados',
  alerts: 'Atenção',
}
function match(b: Bed, key: string) {
  return (
    key === 'all' ||
    key === b.state ||
    (key === 'Occupied' && b.state === 'OccupiedAbsent') ||
    (key === 'Cleaning' && b.state === 'CleaningPending') ||
    (key === 'alerts' &&
      (!b.online || nodeHealth(b) < 5 || b.observation === 'Unknown' || b.state === 'OccupiedAbsent'))
  )
}
function cardContent(b: Bed) {
  const count = nodeHealth(b)
  return `<div class="bedtop"><h2>Leito ${num(b.bed)}</h2><span class="net ${b.online ? '' : 'offline'}" title="${b.online ? 'Conectado' : 'Dados atrasados'}">${icon(b.online ? 'wifi' : 'lost', 19)}</span></div>
    <div class="picture ${b.state}">${illustration(false, b.observation === 'Occupied')}</div>
    ${pill(b)}
    <div class="elapsed">${b.online ? icon('clock', 14) + ' Há ' + duration(Date.now() - b.since) : icon('alert', 14) + ' Dados atrasados'}</div>
    <div class="cardfoot"><div class="readings ${count < 5 ? 'warn' : ''}">${icon('pulse', 16)} ${b.online ? count + '/5 sensores' : 'Sem conexão'}</div>${icon('right', 16)}</div>`
}
export function mapPage(role: Role) {
  return `<div class="page-head"><div><h1>Mapa de leitos</h1><p id="summary"></p></div>
    ${role === 'demo' ? `<button class="btn primary" data-do="scenario">${icon('play', 17)} Simular cenário</button>` : ''}</div>
    <div class="filterbar" role="group" aria-label="Filtrar leitos">${Object.entries(filters)
      .map(
        ([key, label]) =>
          `<button data-do="filter" data-filter="${key}"><i class="${key}"></i>${label} <span></span></button>`,
      )
      .join('')}</div>
    <section id="beds"></section><p class="empty panel" hidden>Nenhum leito neste filtro.</p>
    <footer><span>${icon('live', 17)} Telemetria via MQTT</span><span id="last"></span></footer>`
}
export function updateMap(beds: Bed[], filter: string) {
  const section = document.querySelector('#beds')!
  document.querySelector('#summary')!.textContent =
    'UTI virtual · ' + beds.length + ' leitos · ' + beds.filter((b) => b.online).length + ' conectados'
  document.querySelectorAll<HTMLElement>('[data-filter]').forEach((button) => {
    const key = button.dataset.filter!
    button.setAttribute('aria-pressed', String(key === filter))
    button.querySelector('span')!.textContent = String(beds.filter((b) => match(b, key)).length)
  })
  for (const b of beds) {
    let link = document.getElementById(b.bed)
    if (!link) {
      link = document.createElement('a')
      link.id = b.bed
      link.className = 'panel bedcard'
      link.setAttribute('href', '#leito/' + b.bed)
      section.append(link)
    }
    link.hidden = !match(b, filter)
    const revision = [b.state, b.online, b.observation, nodeHealth(b), duration(Date.now() - b.since)].join()
    if (link.dataset.revision !== revision) {
      link.dataset.revision = revision
      link.innerHTML = cardContent(b)
    }
  }
  document.querySelector<HTMLElement>('.empty')!.hidden = beds.some((b) => match(b, filter))
  document.querySelector('#last')!.textContent =
    'Última leitura · ' + time(Math.max(0, ...beds.map((b) => b.telemetry?.ts || 0)))
}

export const parts: Record<string, string> = {
  pose: 'A silhueta mostra a posição definida no simulador. A borda precisa acumular evidência para mudar a decisão de ocupação.',
  nurse:
    'O apoio de um profissional pode aumentar a pressão no colchão por alguns instantes. Teste se a fusão evita uma falsa entrada.',
  badge:
    'O toque envia o crachá pelo nó. Para concluir a limpeza, o mesmo responsável deve tocar novamente após o tempo mínimo e a desocupação confirmada.',
  link: 'O nó segue medindo sem rede. Ao reconectar, entrega os eventos pendentes em ordem. O servidor precisa de telemetria atual para confirmar o leito livre.',
  led: 'Exibe a decisão de ocupação transmitida pelo nó. Se a telemetria atrasar, o painel deixa de indicar uma decisão atual.',
  radar:
    'O radar detecta presença e movimento. Em caso de falha, o nó usa apenas os canais de pressão saudáveis.',
}
export function explain(part: string) {
  return (
    parts[part] ||
    'O sensor ' +
      part.toUpperCase() +
      ' mede a pressão em uma região do colchão. A escala do conversor vai de 0 a 4095. Se detectar uma falha, a borda exclui esse canal da fusão.'
  )
}
export function detail(b: Bed, beds: Bed[], node: NodeInfo | undefined, role: Role) {
  return `<a href="#mapa" class="crumb">${icon('back', 16)} Mapa de leitos</a>
   <div class="page-head"><div class="row"><h1><select aria-label="Selecionar leito" id="choose">${beds.map((v) => `<option value="${v.bed}" ${v === b ? 'selected' : ''}>Leito ${num(v.bed)}</option>`).join('')}</select></h1><span id="state"></span></div>
   <div class="row" id="commands"></div></div>
   <div class="detail">
   <article class="panel viewer"><div class="viewer-head"><h2>Vista do leito</h2><span id="signal"></span></div>
   <div id="art">${bedArt(b, node)}</div>
   <div class="legend"><span><i></i>Pressão</span><span><i></i>Presença no radar</span><span><i></i>Falha</span><span><i></i>Sem sinal</span></div>
   <p id="hint">${icon('help', 17)} Selecione um componente para ver detalhes${role === 'demo' ? ' e simular alterações' : ''}.</p></article>
   <div class="layers"><section id="layers" class="panel"></section>
   <div class="tools panel">
   ${role === 'demo' ? `<button class="btn primary" data-do="pose">${icon('user')} Paciente</button><button class="btn" data-do="sensor">${icon('fault')} Sensores</button>` : ''}
   ${role !== 'gestao' ? `<button class="btn" data-do="badge">${icon('badge')} Crachá NFC</button>` : ''}
   ${role === 'demo' ? `<button class="btn" data-do="reboot">${icon('reset')} Reiniciar nó</button>` : ''}</div></div>
   </div>
   <article class="panel timeline"><h2>Histórico do leito</h2><div id="events"></div></article>`
}
export function updateDetail(
  b: Bed,
  node: NodeInfo | undefined,
  log: EventRow[],
  session: Session,
  latency: string,
) {
  const t = b.online ? b.telemetry : null
  updateArt(document.getElementById('art')!, b, node)
  setHTML(document.querySelector('#state')!, pill(b))
  const buttons = document.getElementById('commands')!
  if (session.role !== 'gestao' && buttons.dataset.state !== b.state) {
    const action = {
      Available: 'reserve',
      Reserved: 'cancel',
      Occupied: 'discharge',
      OccupiedAbsent: 'discharge',
      Blocked: 'unblock',
      Cleaning: '',
      CleaningPending: '',
    }[b.state]
    buttons.innerHTML = (b.state === 'Blocked' ? ['unblock'] : [action, 'block'])
      .filter(Boolean)
      .map(
        (key) =>
          `<button class="btn ${key === 'block' ? '' : 'primary'}" data-do="command" data-command="${key}">${commands[key]}</button>`,
      )
      .join('')
    buttons.dataset.state = b.state
  }
  const active = log.filter((e) => e.kind !== 'demo' || e.data.action !== 'badge')
  const badge = active.find((e) => e.kind === 'badge')
  const repeat = b.state === 'Cleaning' && b.observation === 'Vacant' && badge?.data.result === 'refused'
  const warning = active.find((e) => e.ts >= b.since && alertText(e))
  const score =
    t?.score == null
      ? '—'
      : t.score.toLocaleString('pt-BR', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
  const layer = (name: string, ts: number | undefined | null, value: string, text: string) =>
    `<div class="layer"><div class="layer-head">${name}<time>${time(ts)}</time></div><strong>${value}</strong><div>${text}</div></div>`
  setHTML(
    document.getElementById('signal')!,
    b.online ? icon('wifi', 16) + ' Conectado' : icon('lost', 16) + ' Dados atrasados',
  )
  const pending =
    (node?.pending ? ' · ' + node.pending + ' na fila' : '') +
    (t?.dropped ? ' · ' + t.dropped + ' descartados' : '')
  const channels = t?.health
    .map(
      (v, i) =>
        `<span class="${v === 'Ok' ? '' : 'warn'}" title="${esc(health[v])}">${'ABCD'[i] || 'Radar'} · ${v === 'Ok' ? 'OK' : esc(health[v])}</span>`,
    )
    .join('')
  document.getElementById('layers')!.innerHTML =
    (session.role === 'demo'
      ? layer(
          'Simulador',
          node?.pose_since,
          node ? esc(poses[node.pose]) : 'Sem dados',
          node?.nurse ? 'Apoio da enfermagem desde ' + time(node.nurse_since) : 'Posição real na simulação',
        )
      : '') +
    layer(
      'Borda',
      t?.ts,
      !t ? 'Sem telemetria' : t.occupied ? 'Ocupado' : 'Livre',
      `Score ${score} · Evidência ${t ? (t.evidence_ms / 1000).toLocaleString('pt-BR') + ' s' : '—'}${pending}
      ${t?.degraded ? ' · Modo degradado' : ''}<div class="channels">${channels || ''}</div>
      ${t?.decision_ts ? 'Última mudança às ' + time(t.decision_ts) : ''}`,
    ) +
    layer(
      'Servidor',
      b.since,
      states[b.state],
      `${observations[b.observation]} · Há ${duration(Date.now() - b.since)}
      ${warning ? `<p class="warn">${esc(alertText(warning))}</p>` : ''}
      ${repeat ? '<p>Aproxime novamente o crachá do responsável.</p>' : ''}
      ${latency ? `<p>${esc(latency)}</p>` : ''}`,
    )
  const events = active
    .slice(0, 12)
    .map(
      (e) =>
        `<div><time>${time(e.ts)}</time><b>${esc(describe(e))}</b><span>${esc(alertText(e) || e.data.actor || '')}</span></div>`,
    )
    .join('')
  setHTML(document.getElementById('events')!, events || '<p>Aguardando eventos.</p>')
}
