import type { Bed, Demo, EventRow, Session } from './types'
import { loginPage, layout, mapPage, updateMap, detail, updateDetail, explain } from './views'
import { action, dialog, notify } from './actions'
import { evaluation } from './evaluation'
import { cleaning, updateCleaning } from './cleaning'
import { faults, updateFaults } from './faults'
import { num } from './ui'

const app = document.getElementById('app')!
let session: Session | undefined
let beds: Bed[] = []
let demo: Demo | undefined
let events: EventRow[] = []
let socket: WebSocket | undefined
let page = '',
  filter = 'all',
  selected = '',
  version = 0,
  lastFrame = 0
let busy = false
const measures = new Map<
  string,
  { start: number; poseTime: number; desired: boolean; elapsed?: number; sourceElapsed?: number; seq: number }
>()

async function api(path: string, data?: object) {
  const response = await fetch(
    '/api/' + path,
    data
      ? { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data) }
      : {},
  )
  if (!response.ok) {
    if (response.status === 401 && session) signIn()
    const error = await response.json().catch(() => null)
    throw new Error(
      error?.error ||
        (
          {
            401: 'Sessão encerrada. Entre novamente.',
            403: 'Seu perfil não permite essa ação.',
            409: 'Ação indisponível no estado atual. Verifique o leito e se já há um evento confirmado.',
            502: 'O simulador não respondeu.',
          } as Record<number, string>
        )[response.status] ||
        'O servidor não conseguiu realizar a ação.',
    )
  }
  return response.status === 204 ? null : response.json()
}

function signIn() {
  session = undefined
  version++
  socket?.close()
  socket = demo = undefined
  lastFrame = 0
  page = selected = ''
  filter = 'all'
  beds = []
  events = []
  measures.clear()
  dialog.close()
  document.title = 'Giro · Acesso ao painel'
  app.innerHTML = loginPage()
  const form = document.querySelector<HTMLFormElement>('#login')!
  form.onsubmit = async (e) => {
    e.preventDefault()
    const button = form.querySelector<HTMLButtonElement>('.primary')!
    if (button.disabled) return
    button.disabled = true
    try {
      start(await api('login', Object.fromEntries(new FormData(form))))
    } catch (err) {
      form.querySelector('#error')!.textContent =
        err instanceof TypeError
          ? 'Servidor indisponível. Tente novamente em instantes.'
          : (err as Error).message
    } finally {
      button.disabled = false
    }
  }
}
async function logout() {
  await api('logout', {})
  history.replaceState(null, '', location.pathname)
  signIn()
}
function connect() {
  if (!session) return
  const ws = new WebSocket(new URL('/api/ws', location.href.replace(/^http/, 'ws')))
  socket = ws
  ws.onmessage = (event) => {
    if (ws !== socket || !session) return
    lastFrame = Date.now()
    beds = JSON.parse(event.data)
    for (const b of beds) {
      const m = measures.get(b.bed)
      if (
        m &&
        !m.elapsed &&
        b.online &&
        b.seq > m.seq &&
        b.observation === (m.desired ? 'Occupied' : 'Vacant')
      ) {
        m.elapsed = performance.now() - m.start
        // A clock from another host may differ. Only report the physical
        // interval if it fits inside the browser's monotonic round trip.
        const delta = lastFrame - m.poseTime
        if (delta >= 0 && delta <= m.elapsed + 2) m.sourceElapsed = delta
      }
    }
    connection(true)
    if (!page) route()
    else render()
  }
  ws.onclose = () => {
    if (socket !== ws || !session) return
    connection(false)
    setTimeout(async () => {
      if (socket !== ws || !session) return
      await api('session').catch(() => null)
      if (socket === ws && session) connect()
    }, 1500)
  }
}
function connection(up: boolean) {
  const label = document.querySelector<HTMLElement>('#connection')
  if (!label) return
  label.textContent = up ? 'Ao vivo' : 'Reconectando'
  label.classList.toggle('up', up)
  if (!up) {
    beds = beds.map((b) => ({ ...b, online: false, observation: 'Unknown' }))
    render()
  }
}
function start(s: Session) {
  session = s
  app.innerHTML = layout(s)
  document.querySelector('main')!.innerHTML = '<p class="loading">Aguardando dados do servidor…</p>'
  connect()
}
function route() {
  if (!session || !beds.length) return
  version++
  dialog.close()
  const [path, id] = location.hash.slice(1).split('/')
  selected = beds.find((b) => b.bed === id)?.bed || ''
  page =
    path === 'leito' && selected
      ? 'leito'
      : path === 'falhas' && session.role === 'demo'
        ? 'falhas'
        : ['higienizacao', 'avaliacao'].includes(path)
          ? path
          : 'mapa'
  document.querySelectorAll('nav a').forEach((a) => {
    if (a.getAttribute('href') === '#' + (page === 'leito' ? 'mapa' : page))
      a.setAttribute('aria-current', 'page')
    else a.removeAttribute('aria-current')
  })
  events = []
  document.querySelector('main')!.innerHTML = ''
  render()
  window.scrollTo(0, 0)
  void refresh()
}
function render() {
  const main = document.querySelector('main')
  if (!main || !session || !page) return
  const first = !main.firstElementChild
  if (page === 'mapa') {
    if (first) main.innerHTML = mapPage(session.role)
    updateMap(beds, filter)
  } else if (page === 'leito') {
    const b = beds.find((b) => b.bed === selected)!
    const node = demo?.beds.find((n) => n.bed === selected)
    if (first) main.innerHTML = detail(b, beds, node, session.role)
    const m = measures.get(selected)
    const latency = !m
      ? ''
      : m.elapsed
        ? (m.sourceElapsed != null ? 'Postura até o painel · ' : 'Comando até o painel · ') +
          ((m.sourceElapsed ?? m.elapsed) / 1000).toLocaleString('pt-BR', { maximumFractionDigits: 2 }) +
          ' s'
        : 'Aguardando transição de ocupação'
    updateDetail(b, node, events, session, latency)
  } else if (page === 'avaliacao') {
    if (first) main.innerHTML = evaluation(session.role === 'demo')
  } else if (page === 'higienizacao') {
    if (first) main.innerHTML = cleaning(beds, events, session)
    else updateCleaning(main, beds, events, session)
  } else if (page === 'falhas') {
    if (!demo) main.innerHTML = '<p class="loading">Conectando ao simulador…</p>'
    else if (!main.querySelector('.fx-page')) main.innerHTML = faults(beds, demo, events)
    else updateFaults(main, beds, demo, events)
  }
  const title = page === 'leito' ? 'Leito ' + num(selected) : main.querySelector('h1')?.textContent
  if (title) document.title = title + ' · Giro'
}
async function refresh() {
  if (!session || !page || busy) return
  busy = true
  const id = version
  const logPath =
    page === 'higienizacao'
      ? 'cleaning?limit=1000'
      : page === 'falhas'
        ? 'events?limit=200'
        : page === 'leito'
          ? 'events?bed=' + selected
          : ''
  try {
    const [snapshot, log] = await Promise.all([
      session.role === 'demo' && ['leito', 'falhas'].includes(page) ? api('demo') : undefined,
      logPath ? api(logPath) : [],
    ])
    if (version !== id) return
    demo = snapshot
    if (demo) {
      for (const node of demo.beds) {
        const m = measures.get(node.bed)
        if (m && node.pose_since > m.poseTime) measures.delete(node.bed)
      }
    }
    events = log
    if (logPath) render()
  } catch {
    if (id === version && session) {
      demo = undefined
      if (page === 'falhas')
        document.querySelector('main')!.innerHTML =
          '<p class="loading">Simulador indisponível. Tentando novamente…</p>'
    }
  } finally {
    busy = false
    if (id !== version && session) void refresh()
  }
}
async function send(action: string, params: Record<string, unknown> = {}) {
  const bed = String(params.bed)
  if (action === 'command') {
    await api('beds/' + bed + '/commands', { action: params.command })
  } else {
    const start = performance.now()
    const previous = beds.find((b) => b.bed === bed)
    const reply = await api('demo', { action, ...params })
    if (action === 'pose' && previous) {
      measures.delete(bed)
      if (
        (previous.observation === 'Vacant' && params.pose !== 'empty') ||
        (previous.observation === 'Occupied' && params.pose === 'empty')
      ) {
        measures.set(bed, {
          start,
          poseTime: reply.pose_since,
          desired: params.pose !== 'empty',
          seq: previous.seq,
        })
      }
    }
    if (action === 'reset') {
      measures.clear()
      filter = 'all'
    }
    if (action === 'restart_server') {
      signIn()
      return
    }
  }
  void refresh()
}
function activate(el: HTMLElement) {
  const op = el.dataset.do
  if (op === 'eye') {
    const input = document.querySelector<HTMLInputElement>('[name=password]')!
    input.type = input.type === 'password' ? 'text' : 'password'
    el.setAttribute('aria-label', input.type === 'password' ? 'Mostrar senha' : 'Ocultar senha')
  } else if (op === 'close') dialog.close()
  else if (op === 'filter') {
    filter = el.dataset.filter!
    render()
  } else if (session && op === 'scenario') {
    const id = version
    api('demo')
      .then((snapshot) => {
        if (id === version && session) action(el, selected, { beds, demo: snapshot, session, send, logout })
      })
      .catch(() => notify('Não foi possível consultar o simulador.'))
  } else if (session) action(el, selected, { beds, demo, session, send, logout })
}
document.addEventListener('click', (e) => {
  const el = (e.target as Element).closest<HTMLElement>('[data-do],[data-part]')
  if (el) activate(el)
})
document.addEventListener('keydown', (e) => {
  const el = (e.target as Element).closest<HTMLElement>('[data-part]')
  if (el && (e.key === 'Enter' || e.key === ' ')) {
    e.preventDefault()
    activate(el)
  }
})
for (const event of ['mouseover', 'focusin'])
  document.addEventListener(event, (e) => {
    const el = (e.target as Element).closest<HTMLElement>('[data-part]')
    if (el) document.getElementById('hint')!.textContent = explain(el.dataset.part!)
  })
document.addEventListener('change', (e) => {
  const select = e.target as HTMLSelectElement
  if (select.id === 'choose') location.hash = 'leito/' + select.value
})
window.addEventListener('hashchange', route)
setInterval(() => {
  if (!session) return
  if (lastFrame && Date.now() - lastFrame > 5000 && socket?.readyState === WebSocket.OPEN) {
    socket.close()
    connection(false)
  }
  if (!document.hidden) void refresh()
}, 1000)
api('session')
  .then(start)
  .catch(() => signIn())
