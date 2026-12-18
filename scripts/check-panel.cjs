#!/usr/bin/env node
// Run against an isolated local demo. This resets the shared ward twice.
// Playwright and its Chromium binary are supplied by the test environment.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const { chromium } = require('playwright')

const base = new URL(process.env.GIRO_URL || 'http://127.0.0.1:18080')
assert(['127.0.0.1', 'localhost', '[::1]'].includes(base.hostname), 'Use uma demonstração local isolada.')
const envFile = path.resolve(__dirname, '../.giro/demo.env')
const env = fs.existsSync(envFile) ? fs.readFileSync(envFile, 'utf8') : ''
const passwords = {}
for (const role of ['demo', 'gestao', 'enfermagem']) {
  const key = 'GIRO_PASSWORD_' + role.toUpperCase()
  const value = env.split(/\r?\n/).find(line => line.startsWith(key + '='))
  passwords[role] = process.env[key] || value?.slice(key.length + 1).trim().replace(/^['"]|['"]$/g, '')
  assert(passwords[role], 'Falta ' + key + '. Execute scripts/bootstrap.sh.')
}

async function checkPanel(page) {
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  const el = selector => page.locator(selector)
  const click = selector => el(selector).click()
  const visible = selector => el(selector).waitFor({ state: 'visible' })
  const text = (selector, hasText) => el(selector).filter({ hasText }).waitFor()
  const confirm = async () => {
    await click('dialog[open] button[type=submit]')
    await el('dialog').waitFor({ state: 'hidden' })
  }
  const login = async role => {
    await el('#login [name=role]').selectOption(role)
    await el('#login [name=password]').fill(passwords[role])
    await click('#login .primary')
    await visible('#connection.up')
    await visible('#bed-10')
    assert.equal(await el('#beds .bedcard').count(), 10)
  }
  const logout = async () => {
    await click('[data-do=account]')
    await confirm()
    await visible('#login')
  }
  const reset = async () => {
    await click('nav [href="#falhas"]')
    await click('[data-do=reset]')
    await confirm()
    await click('nav [href="#mapa"]')
    // Don't accept the last WebSocket frame from before the reset. The nodes
    // need a few seconds to confirm vacancy again after they restart.
    await page.waitForFunction(async () => {
      const beds = await (await fetch('/api/beds', { cache: 'no-store' })).json()
      return beds.length === 10 && beds.every(bed => bed.online && bed.observation === 'Vacant')
    }, undefined, { polling: 500 })
    await text('#summary', '10 conectados')
    await text('[data-filter=alerts] span', /^0$/)
    assert.equal(await el('#beds .state.Available').count(), 10)
  }
  const layout = async () => {
    for (const width of [320, 390, 768, 1366]) {
      await page.setViewportSize({ width, height: 860 })
      const actual = await page.evaluate(async () => {
        await document.fonts.ready
        await new Promise(resolve => requestAnimationFrame(resolve))
        return document.documentElement.scrollWidth
      })
      assert(actual <= width, `Rolagem horizontal em ${page.url()} (${actual} > ${width} px)`)
    }
  }

  await page.goto(base.href)
  await visible('#login')
  await layout()
  await login('demo')
  await reset()
  try {
    await layout()
    await click('[data-do=scenario]')
    await el('dialog [name=bed]').selectOption('bed-01')
    await el('dialog [name=test]').selectOption('fault')
    await confirm()
    await text('#layers .channels', 'A · Sem leitura')
    await visible('#state .Occupied')
    await text('#layers', 'até o painel')
    await text('#layers', 'Última mudança')
    await layout()

    await el('[data-part=a]').press('Enter')
    assert.equal(await el('dialog[open] [name=kind]').inputValue(), 'restore')
    await confirm()
    await text('#layers .channels', 'A · OK')
    for (const signal of ['Dados atrasados', 'Conectado']) {
      await click('[data-part=link] .ba-name')
      await confirm()
      await text('#signal', signal)
      // Link controls use a separate polling channel from the WebSocket.
      await page.waitForResponse(async response =>
        response.url() === new URL('/api/demo', base).href &&
        response.request().method() === 'GET' && response.ok() &&
        (await response.json()).links['bed-01'] === (signal === 'Conectado'))
    }
    await text('#layers', 'Presença confirmada')
    console.log('OK  Admissão sem o sensor A, restauração do canal e reconexão do leito')

    await click('[data-command=discharge]')
    await confirm()
    await visible('#state .CleaningPending')
    await click('[data-part=badge] .ba-name')
    await confirm()
    await visible('#state .Cleaning')
    await click('nav [href="#higienizacao"]')
    await text('[data-log-bed="bed-01"]', 'Iniciada')
    await click('[data-task="bed-01"] button')
    await confirm()
    await text('[data-log-bed="bed-01"]', 'Recusada')
    await text('[data-task="bed-01"]', 'Em higienização')
    await layout()
    console.log('OK  Crachá NFC iniciou a higienização e a nova leitura não liberou o leito ocupado')

    await click('nav [href="#falhas"]')
    await text('.fx-history', 'demo-')
    await layout()
    await click('nav [href="#avaliacao"]')
    await visible('.ev-matrix')
    assert.equal(await el('[data-detector]').count(), 5)
    assert.equal(await el('.ev-chart svg').count(), 2)
    await click('[data-detector="0"]')
    await text('.ev-matrix', 'v1-A')
    await layout()
    console.log('OK  Auditoria, avaliação e larguras de 320 a 1366 px')
  } finally {
    await page.keyboard.press('Escape')
    await reset()
  }
  await logout()

  for (const role of ['gestao', 'enfermagem']) {
    await login(role)
    assert.equal(await el('nav [href="#falhas"], [data-do=scenario]').count(), 0)
    await click('#bed-01')
    await visible('#state .Available')
    assert.equal(await el('[data-command]').count(), role === 'gestao' ? 0 : 2)
    assert.equal(await el('[data-do=badge]').count(), role === 'gestao' ? 0 : 1)
    await logout()
  }
  assert.deepEqual(errors, [])
  console.log('OK  Perfis de demonstração, gestão e enfermagem')
}

async function main() {
  const browser = await chromium.launch({ headless: true, executablePath: process.env.GIRO_CHROMIUM })
  try {
    const page = await browser.newPage({ viewport: { width: 1366, height: 860 } })
    page.setDefaultTimeout(20_000)
    await checkPanel(page)
  } finally {
    await browser.close()
  }
}

main().catch(error => {
  let message = String(error.stack || error)
  for (const password of Object.values(passwords)) message = message.replaceAll(password, '[oculta]')
  console.error(message)
  process.exitCode = 1
})
