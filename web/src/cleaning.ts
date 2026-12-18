import type { Bed, EventRow, Session } from './types'
import { alertText, esc, icon, num } from './ui'

const dateTime = new Intl.DateTimeFormat('pt-BR', {
  day: '2-digit',
  month: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
})
const stamp = (ms: number) => dateTime.format(ms).replace(',', '')
const bedName = (id: string) => 'Leito ' + num(id)
const staffId = (id: unknown) => (Number.isSafeInteger(id) ? String(id) : '')
const validBed = (id: string) => /^bed-\d+$/.test(id)
const pad = (x: number) => String(x).padStart(2, '0')

function duration(ms: number): string {
  const sec = Math.max(0, Math.floor(ms / 1000))
  return [Math.floor(sec / 3600), Math.floor(sec / 60) % 60, sec % 60].map(pad).join(':')
}

function result(event: EventRow): string {
  const { data } = event
  switch (data.result) {
    case 'started':
      return '<span class="cl-tag cl-blue">Iniciada</span>'
    case 'completed':
      return '<span class="cl-tag cl-green">Concluída</span>'
    case 'interrupted':
      return '<span class="cl-tag cl-amber">Interrompida</span><small>Bloqueio do leito.</small>'
    default:
      return `<span class="cl-tag cl-red">Recusada</span><small>${esc(alertText(event) || 'Não foi possível validar o crachá.')}</small>`
  }
}

function historyRows(log: EventRow[]): string {
  return log
    .filter((e) => validBed(e.bed))
    .map((event) => {
      const { bed, data, ts } = event
      const responsible = staffId(data.responsible ?? (data.result === 'started' ? data.staff : null))
      const actor = staffId(data.staff)
      const start = data.result === 'started' ? ts : data.started_at
      const closed = data.result === 'completed' || data.result === 'interrupted'
      return `<tr data-log-bed="${bed}" data-owner="${responsible}" data-actor="${actor}">
      <th scope="row">${bedName(bed)}</th>
      <td data-label="Responsável">${responsible ? '#' + responsible : '—'}
        ${actor && actor !== responsible ? `<small>Toque de #${actor}</small>` : ''}</td>
      <td data-label="Início">${Number.isFinite(start) ? stamp(start) : '—'}</td>
      <td data-label="Fim">${closed ? stamp(ts) : '—'}</td>
      <td data-label="Duração">${Number.isFinite(data.duration_ms) ? duration(data.duration_ms) : '—'}</td>
      <td data-label="Registro">${result(event)}${data.result === 'refused' ? `<small>Tentativa em ${stamp(ts)}</small>` : ''}</td>
    </tr>`
    })
    .join('')
}

function options(beds: Bed[], log: EventRow[]) {
  const ids = new Set([...beds, ...log].map((b) => b.bed).filter(validBed))
  const staff = new Set(
    log.flatMap(({ data }) => [staffId(data.staff), staffId(data.responsible)]).filter(Boolean),
  )
  return {
    bed:
      '<option value="">Todos os leitos</option>' +
      [...ids]
        .sort()
        .map((id) => `<option value="${id}">${bedName(id)}</option>`)
        .join(''),
    staff:
      '<option value="">Todos os funcionários</option>' +
      [...staff]
        .sort((a, b) => Number(a) - Number(b))
        .map((id) => `<option value="${id}">#${id}</option>`)
        .join(''),
  }
}

function instruction(bed: Bed, session: Session, elapsed: number): string {
  if (!bed.online) return 'Conexão indisponível. Aguarde o retorno do nó.'
  if (bed.state === 'CleaningPending') return 'Aguarda o primeiro toque do crachá.'
  if (bed.observation === 'Occupied') return 'Após a desocupação, aproxime o mesmo crachá novamente.'
  if (bed.observation !== 'Vacant') return 'Aguarde a confirmação de desocupação antes do novo toque.'
  if (elapsed < session.cleaning_ms)
    return `Faltam ${duration(session.cleaning_ms - elapsed + 999)} para o tempo mínimo.`
  return 'Desocupação confirmada. Aproxime o mesmo crachá para concluir.'
}

function queue(beds: Bed[], log: EventRow[], session: Session): string {
  const rows = beds.filter(
    (b) => validBed(b.bed) && (b.state === 'CleaningPending' || b.state === 'Cleaning'),
  )
  return (
    rows
      .map((b) => {
        const active = b.state === 'Cleaning'
        const elapsed = Date.now() - b.since
        const start =
          active && log.find((e) => e.bed === b.bed && e.ts === b.since && e.data.result === 'started')
        const owner = start && staffId(start.data.staff)
        return `<div class="cl-task" data-task="${b.bed}">
      <strong>${bedName(b.bed)}</strong>
      <div><span class="cl-tag ${active ? 'cl-blue' : 'cl-amber'}">${active ? 'Em higienização' : 'Pendente'}</span>
        ${owner ? `<small>Responsável #${owner}</small>` : ''}</div>
      <div class="cl-clock">${duration(elapsed)}<small>${active ? 'de higienização' : 'de espera'}</small></div>
      <div class="cl-hint">${instruction(b, session, elapsed)}</div>
      ${session.role === 'gestao' ? '' : `<button class="btn primary" type="button" data-do="badge" data-bed="${b.bed}" aria-label="Aproximar crachá no ${bedName(b.bed)}">${icon('badge')}Aproximar crachá</button>`}
    </div>`
      })
      .join('') ||
    '<p class="cl-empty" data-task="none">Nenhum leito em higienização ou na fila de espera.</p>'
  )
}

function countLabel(n: number): string {
  return n === 1 ? '1 registro' : `${n} registros`
}

export function cleaning(beds: Bed[], log: EventRow[], session: Session): string {
  const filter = options(beds, log)
  return `<div class="cl-page">
    <div class="page-head"><h1>Higienização</h1></div>
    <section class="panel cl-work">
      <div class="cl-head"><h2>Fila de higienização</h2><span>Tempo mínimo <b>${duration(session.cleaning_ms)}</b></span></div>
      <div class="cl-queue">${queue(beds, log, session)}</div>
    </section>
    <section class="panel cl-history">
      <div class="cl-head">
        <div><h2>Histórico</h2><span class="cl-count" role="status">${countLabel(log.length)}</span></div>
        <div class="cl-filters">
          <label>Leito<select name="bed">${filter.bed}</select></label>
          <label>Funcionário<select name="staff">${filter.staff}</select></label>
          <button type="button" class="btn cl-reset" disabled>Limpar filtros</button>
        </div>
      </div>
      <table aria-label="Histórico de higienização" ${log.length ? '' : 'hidden'}>
        <thead><tr><th>Leito</th><th>Responsável</th><th>Início</th><th>Fim</th><th>Duração</th><th>Registro</th></tr></thead>
        <tbody>${historyRows(log)}</tbody>
      </table>
      <p class="cl-empty" ${log.length ? 'hidden' : ''}>Nenhum registro de higienização nesta demonstração.</p>
    </section>
  </div>`
}

function filterHistory(page: HTMLElement) {
  const bed = page.querySelector<HTMLSelectElement>('[name=bed]')!.value
  const staff = page.querySelector<HTMLSelectElement>('[name=staff]')!.value
  let visible = 0
  const table = page.querySelector('table')!
  for (const row of table.tBodies[0].rows) {
    const data = row.dataset
    row.hidden = (!!bed && data.logBed !== bed) || (!!staff && data.owner !== staff && data.actor !== staff)
    if (!row.hidden) visible++
  }
  const filtered = !!bed || !!staff
  table.hidden = !visible
  const empty = page.querySelector<HTMLElement>('.cl-history .cl-empty')!
  empty.hidden = !!visible
  empty.textContent = filtered
    ? 'Nenhum registro corresponde aos filtros.'
    : 'Nenhum registro de higienização nesta demonstração.'
  page.querySelector('.cl-count')!.textContent = countLabel(visible)
  page.querySelector<HTMLButtonElement>('.cl-reset')!.disabled = !filtered
}

if (typeof document !== 'undefined') {
  document.addEventListener('change', (event) => {
    const page = event.target instanceof HTMLSelectElement && event.target.closest<HTMLElement>('.cl-page')
    if (page) filterHistory(page)
  })
  document.addEventListener('click', (event) => {
    const page =
      event.target instanceof Element && event.target.closest('.cl-reset')?.closest<HTMLElement>('.cl-page')
    if (!page) return
    page.querySelectorAll('select').forEach((select) => {
      select.value = ''
    })
    filterHistory(page)
    page.querySelector('select')?.focus()
  })
}

const previousLog = new WeakMap<HTMLElement, string>()

export function updateCleaning(root: HTMLElement, beds: Bed[], log: EventRow[], session: Session): void {
  const page = root.querySelector<HTMLElement>('.cl-page')
  if (!page) return
  const list = page.querySelector<HTMLElement>('.cl-queue')!
  const next = document.createElement('div')
  next.innerHTML = queue(beds, log, session)
  // Update the changing cells in place. Keep a focused badge button mounted.
  const oldRows = new Map(Array.from(list.children, (row) => [row.getAttribute('data-task'), row]))
  for (const row of Array.from(next.children)) {
    const id = row.getAttribute('data-task')
    const current = oldRows.get(id)
    oldRows.delete(id)
    if (!current) list.append(row)
    else if (current.children.length !== row.children.length) current.replaceWith(row)
    else
      Array.from(row.children).forEach((cell, index) => {
        const old = current.children[index]
        if (old.tagName !== 'BUTTON' && old.outerHTML !== cell.outerHTML) old.replaceWith(cell)
      })
  }
  oldRows.forEach((row) => row.remove())
  const key = JSON.stringify([beds.map((b) => b.bed), log])
  if (previousLog.get(page) === key) return
  previousLog.set(page, key)
  const filter = options(beds, log)
  for (const name of ['bed', 'staff'] as const) {
    const select = page.querySelector<HTMLSelectElement>(`[name="${name}"]`)!
    const value = select.value
    if (select.innerHTML !== filter[name]) {
      select.innerHTML = filter[name]
      select.value = value
      if (select.selectedIndex < 0) select.selectedIndex = 0
    }
  }
  page.querySelector('tbody')!.innerHTML = historyRows(log)
  filterHistory(page)
}
