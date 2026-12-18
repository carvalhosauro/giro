import type { Bed, Demo, Session } from './types'
import { esc, icon, poses, commands, duration, num } from './ui'
import { roles, explain } from './views'

export const dialog = document.querySelector('dialog')!
type Run = (values: FormData) => Promise<string | void>
export function modal(title: string, body: string, submit?: string, run?: Run) {
  dialog.innerHTML = `<form>
    <div class="modal-head"><h2 id="dialog-title">${esc(title)}</h2><button type="button" data-do="close" aria-label="Fechar">${icon('close', 21)}</button></div>
    ${body}<p role="alert" class="error"></p>
    ${submit ? `<div class="actions"><button type="button" data-do="close" class="btn">Cancelar</button><button type="submit" class="btn primary">${esc(submit)}</button></div>` : ''}</form>`
  const form = dialog.querySelector('form')!
  form.onsubmit = async (e) => {
    e.preventDefault()
    if (!run || form.hasAttribute('aria-busy')) return
    form.setAttribute('aria-busy', 'true')
    const submit = form.querySelector<HTMLButtonElement>('[type=submit]')!
    submit.disabled = true
    try {
      const message = await run(new FormData(form))
      if (dialog.contains(form)) dialog.close()
      if (message) notify(message)
    } catch (err) {
      const problem = err instanceof Error ? err.message : 'Não foi possível concluir a ação.'
      if (dialog.open && dialog.contains(form)) form.querySelector('.error')!.textContent = problem
      else notify(problem)
    } finally {
      submit.disabled = false
      form.removeAttribute('aria-busy')
    }
  }
  dialog.showModal()
}
let timer: number
export function notify(text: string) {
  const toast = document.getElementById('toast')!
  toast.textContent = text
  window.clearTimeout(timer)
  timer = window.setTimeout(() => (toast.textContent = ''), 4700)
}

const targets = { a: 'Pressão A', b: 'Pressão B', c: 'Pressão C', d: 'Pressão D', radar: 'Radar' }
const kinds: Record<string, string> = {
  missing: 'Remover sinal',
  stuck: 'Travar leitura',
  zero: 'Zerar leitura',
  noise: 'Adicionar ruído',
  out_of_range: 'Fora da faixa',
  restore: 'Restaurar canal',
}
const options = (items: Record<string, string>, selected?: string) =>
  Object.entries(items)
    .map(
      ([id, label]) =>
        `<option value="${esc(id)}" ${id === selected ? 'selected' : ''}>${esc(label)}</option>`,
    )
    .join('')
type Submit = (action: string, params?: Record<string, unknown>) => Promise<void>
type Context = { beds: Bed[]; demo?: Demo; session: Session; send: Submit; logout: () => Promise<void> }

export function action(el: HTMLElement, current: string, ctx: Context) {
  const { session, demo, beds, send } = ctx
  const role = session.role
  const { part, command, link } = el.dataset
  const op = part || el.dataset.do!
  const bed = el.dataset.bed || current
  const node = demo?.beds.find((n) => n.bed === bed)
  const title = (label: string) => label + ' · Leito ' + num(bed)
  const selected = part ? el.getAttribute('aria-label') : null
  const info = (part: string) =>
    `<p>${esc(explain(part))}</p>${selected ? '<strong>' + esc(selected) + '</strong>' : ''}`
  if (op === 'account') {
    modal(
      roles[role],
      `<p>Sessão ${esc(session.actor)}</p><p>${role === 'demo' ? 'Você pode controlar os leitos e simular falhas. As mudanças são compartilhadas.' : role === 'gestao' ? 'Acesso de leitura aos estados e registros.' : 'Você pode administrar leitos e registrar higienizações.'}</p>`,
      'Sair do painel',
      ctx.logout,
    )
  } else if (op === 'led' || (part && role !== 'demo' && (role === 'gestao' || part !== 'badge'))) {
    modal(title('Sobre o componente'), info(op))
  } else if (op === 'command' && command) {
    const details: Record<string, string> = {
      discharge: 'O leito passará para a fila de higienização.',
      block:
        'O bloqueio interrompe uma higienização em andamento. Após desbloquear, será necessário higienizar o leito.',
      unblock: 'O leito ficará aguardando higienização.',
      reserve: 'A reserva será confirmada como ocupação quando o nó detectar presença.',
      cancel: 'O leito voltará a ficar disponível.',
    }
    modal(title(commands[command]), `<p>${details[command]}</p>`, commands[command], async () => {
      await send('command', { bed, command })
      return 'Estado do leito atualizado.'
    })
  } else if (op === 'badge') {
    modal(
      title('Leitor NFC'),
      info('badge') +
        `<p>Tempo mínimo de higienização de ${duration(session.cleaning_ms)}.</p><label>Profissional fictício<select name="id">${options({ 1: 'Profissional 01', 2: 'Profissional 02', 3: 'Profissional 03', 7: 'Profissional 07' })}</select></label>`,
      'Aproximar crachá',
      async (data) => {
        await send('badge', { bed, badge_id: Number(data.get('id')) })
        return 'Leitura enviada ao nó. Confira o resultado no histórico.'
      },
    )
  } else if (op === 'pose' || op === 'nurse') {
    if (!node) return notify('Simulador indisponível.')
    modal(
      title('Paciente'),
      info(op) +
        `<label>Posição<select name="pose">${options(poses, node.pose)}</select></label>
      <label class="check"><input type="checkbox" name="nurse" ${node.nurse ? 'checked' : ''}> Apoio da enfermagem</label>`,
      'Aplicar',
      async (data) => {
        if (data.get('pose') !== node.pose) await send('pose', { bed, pose: data.get('pose') })
        if (data.has('nurse') !== node.nurse) await send('nurse', { bed, enabled: data.has('nurse') })
        return 'Simulação atualizada.'
      },
    )
  } else if (op === 'sensor' || Object.hasOwn(targets, op)) {
    if (!node) return notify('Simulador indisponível.')
    modal(
      title('Sensores'),
      `<p id="about"></p><label>Componente<select name="target">${options(targets, op)}</select></label><p id="injected"></p><label>Ação<select name="kind"></select></label>`,
      'Aplicar',
      async (data) => {
        const kind = data.get('kind')
        await send('fault', { bed, target: data.get('target'), kind: kind === 'restore' ? null : kind })
        return kind === 'restore' ? 'Canal restaurado.' : 'Falha aplicada ao simulador.'
      },
    )
    const target = dialog.querySelector<HTMLSelectElement>('[name=target]')!
    const update = () => {
      const fault = node.faults[target.value]
      const kindsShown = { ...kinds }
      if (target.value === 'radar') delete kindsShown.out_of_range
      const label = document.querySelector('[data-part="' + target.value + '"]')?.getAttribute('aria-label')
      dialog.querySelector('#about')!.textContent = explain(target.value)
      dialog.querySelector('#injected')!.textContent =
        (label ? label + ' · ' : '') + (fault ? 'Falha ativa · ' + kinds[fault] : 'Sem falha injetada')
      dialog.querySelector('[name=kind]')!.innerHTML = options(kindsShown, fault ? 'restore' : 'missing')
    }
    target.onchange = update
    update()
  } else if (op === 'link') {
    const key = link || bed
    if (!demo || (key !== 'broker' && key !== 'internet' && !demo.links.broker))
      return notify('Restabeleça o broker antes de alterar este link.')
    const enable = !demo.links[key]
    const name =
      (
        { server: 'Servidor', broker: 'Broker MQTT', internet: 'Internet simulada' } as Record<string, string>
      )[key] || 'Leito ' + num(key)
    const text =
      key === 'internet'
        ? 'Apenas o indicador de acesso externo será alterado. O sistema opera na rede local.'
        : key === 'server'
          ? 'O proxy controla o canal entre o servidor e o broker.'
          : key === 'broker'
            ? 'Todos os leitos e o servidor serão afetados.'
            : explain('link')
    const label = enable ? 'Restaurar conexão' : 'Cortar conexão'
    modal(label + ' · ' + name, '<p>' + text + '</p>', label, async () => {
      await send('link', { link: key, enabled: enable })
      return 'Conexão atualizada.'
    })
  } else if (op === 'scenario') {
    const free = beds.filter(
      (b) =>
        b.state === 'Available' &&
        b.online &&
        b.observation === 'Vacant' &&
        b.telemetry?.health.every((v) => v === 'Ok') &&
        demo?.beds.some(
          (n) => n.bed === b.bed && n.pose === 'empty' && !n.nurse && !Object.keys(n.faults).length,
        ),
    )
    if (!free.length)
      return modal(
        'Simular cenário',
        '<p>É necessário um leito disponível, vazio, conectado e sem falhas. Confira os leitos no mapa ou restaure a demonstração no painel de falhas.</p>',
      )
    modal(
      'Simular cenário',
      `<p>Reserva o leito e deita o paciente. Acompanhe o tempo até a confirmação da ocupação pelo painel. O leito continuará ocupado após o teste.</p>
      <label>Leito<select name="bed">${options(Object.fromEntries(free.map((b) => [b.bed, 'Leito ' + num(b.bed)])))}</select></label>
      <label>Cenário<select name="test"><option value="normal">Admissão sem falha</option><option value="fault">Admissão sem o sensor A</option></select></label>
      <p>Na segunda opção, restaure o sensor depois pelo menu Sensores.</p>`,
      'Iniciar simulação',
      async (data) => {
        const id = String(data.get('bed'))
        await send('command', { bed: id, command: 'reserve' })
        if (data.get('test') === 'fault') await send('fault', { bed: id, target: 'a', kind: 'missing' })
        await send('pose', { bed: id, pose: 'lying_center' })
        location.hash = 'leito/' + id
        return 'Cenário iniciado. Aguarde a decisão da borda.'
      },
    )
  } else {
    const available: Record<string, [string, string]> = {
      reboot: [
        title('Reiniciar nó'),
        'O nó vai reaprender a ocupação. A fila de eventos e a posição do paciente serão mantidas.',
      ],
      replay: [
        title('Reenviar evento'),
        'Reenvia o último evento confirmado. A rejeição de duplicatas aparece no histórico.',
      ],
      forge: [
        title('Testar permissões'),
        'Envia uma mensagem de teste ao tópico de outro leito. A ACL do broker deve bloquear o envio. O painel confirma somente a tentativa.',
      ],
      restart_server: [
        'Reiniciar servidor',
        'O servidor será reiniciado. Todas as sessões serão encerradas. Entre novamente para verificar o estado recuperado.',
      ],
      reset: [
        'Restaurar demonstração',
        'Os dez leitos ficarão vazios. Reservas, higienizações, filas e falhas atuais serão reiniciadas para todos os participantes. A auditoria será preservada.',
      ],
    }
    if (!available[op]) return
    const [label, text] = available[op]
    modal(label, '<p>' + text + '</p>', 'Confirmar', async () => {
      await send(op, ['reset', 'restart_server'].includes(op) ? {} : { bed })
      return op === 'forge'
        ? 'Tentativa enviada ao nó.'
        : op === 'restart_server'
          ? 'Servidor reiniciando. Entre novamente em instantes.'
          : 'Comando enviado.'
    })
  }
}
