import type { Bed, NodeInfo } from './types'
import { health } from './ui'

const sensors = ['a', 'b', 'c', 'd'] as const
const poses: Record<string, string> = {
  empty: 'Fora do leito',
  lying_center: 'Deitado',
  lying_left: 'Lado esq.',
  lying_right: 'Lado dir.',
  sitting_edge: 'Na borda',
  repositioning: 'Mudando posição',
}

type Part = (typeof sensors)[number] | 'link' | 'radar' | 'led' | 'badge' | 'pose' | 'nurse'
type Reading = {
  name: string
  value: string
  tone: 'blue' | 'green' | 'error' | 'idle'
  view?: string
  level?: number
}

// The simulator owns the silhouettes only. Never infer hardware values from
// the selected pose, an injected fault or the administrative bed state.
function readings(b: Bed, node?: NodeInfo): Record<Part, Reading> {
  const t = b.online ? b.telemetry : null
  const radar = t?.radar
  const pose = node && Object.hasOwn(poses, node.pose) ? node.pose : 'unknown'
  const missing = b.online ? 'Sem leitura' : 'Sem sinal'
  function channel(index: number, valid: Reading): Reading {
    const { name } = valid
    if (!t) return { name, value: missing, tone: 'idle' }
    const status = t.health[index]
    if (status && status !== 'Ok') {
      return { name, value: Object.hasOwn(health, status) ? health[status] : 'Falha', tone: 'error' }
    }
    return valid
  }
  function pressure(i: number): Reading {
    const name = 'Pressão ' + sensors[i].toUpperCase()
    const raw = t?.pressure[i]
    // The ring uses the same empty/occupied calibration as giro-core.
    return channel(
      i,
      typeof raw !== 'number' || !Number.isFinite(raw)
        ? { name, value: missing, tone: 'idle' }
        : {
            name,
            tone: 'blue',
            value: raw + ' ADC',
            level: Math.round(100 * Math.min(1, Math.max(0, (raw - 80) / (1830 - 80)))),
          },
    )
  }
  return {
    a: pressure(0),
    b: pressure(1),
    c: pressure(2),
    d: pressure(3),
    radar: channel(4, {
      name: 'Radar',
      tone: !radar ? 'idle' : radar.presence ? 'green' : 'blue',
      value: !radar ? missing : radar.moving ? 'Movimento' : radar.presence ? 'Presença' : 'Sem presença',
      view: radar?.presence || radar?.moving ? 'active' : '',
    }),
    link: { name: 'Conexão', value: b.online ? 'Online' : 'Offline', tone: b.online ? 'green' : 'error' },
    led: {
      name: 'LED local',
      value: !t ? missing : t.occupied ? 'Ocupado' : 'Livre',
      tone: !t ? 'idle' : t.occupied ? 'blue' : 'green',
    },
    badge: { name: 'Leitor NFC', value: 'Crachá', tone: 'blue' },
    pose: { name: 'Paciente', value: poses[pose] ?? 'Sem dados', view: pose, tone: node ? 'blue' : 'idle' },
    nurse: {
      name: 'Enfermagem',
      value: !node ? 'Sem dados' : node.nurse ? 'Com apoio' : 'Sem apoio',
      view: node?.nurse ? 'active' : '',
      tone: node ? 'blue' : 'idle',
    },
  }
}

const icons: Partial<Record<Part, string>> = {
  link: '<path d="M-10-4Q0-13 10-4M-7 0Q0-6 7 0M-4 4Q0 0 4 4"/><circle cy="8" r="1" fill="currentColor"/><path class="ba-off" d="M-10-10 10 10"/>',
  radar: '<circle r="9"/><circle r="5"/><path d="M0 0 8-8"/><circle r="1" fill="currentColor"/>',
  pose: '<circle cy="-5" r="4"/><path d="M-8 8V6Q-8 1 0 1T8 6V8"/>',
  nurse: '<path d="M-3-9H3V-3H9V3H3V9H-3V3H-9V-3H-3Z"/>',
  led: '<circle r="8"/><circle r="4" fill="currentColor"/>',
  badge:
    '<rect x="-9" y="-7" width="18" height="14" rx="3"/><path d="M-4-1Q-3 0-4 1 M-1-3Q1 0-1 3 M2-4Q5 0 2 4"/>',
}

const definitions = `
<defs>
  <pattern id="ba-grid" width="15" height="15" patternUnits="userSpaceOnUse">
    <circle cx="7" cy="7" r=".85" fill="#cbd9ed"/>
  </pattern>
  <linearGradient id="ba-shell" x2="0" y2="1">
    <stop stop-color="#f9fcff"/><stop offset=".48" stop-color="#dfebf8"/><stop offset="1" stop-color="#b6cbe1"/>
  </linearGradient>
  <linearGradient id="ba-sheet" x2="1" y2=".2">
    <stop stop-color="#dfeafb"/><stop offset=".13" stop-color="white"/><stop offset=".8" stop-color="#fbfdff"/><stop offset="1" stop-color="#dce8f8"/>
  </linearGradient>
  <linearGradient id="ba-scrubs" x2=".25" y2="1">
    <stop stop-color="#cee8ff"/><stop offset=".53" stop-color="#acd3fb"/><stop offset="1" stop-color="#87b5ed"/>
  </linearGradient>
  <linearGradient id="ba-cone" x2="0" y2="1">
    <stop stop-color="#3e91ff" stop-opacity=".35"/><stop offset="1" stop-color="#65c6ff" stop-opacity=".01"/>
  </linearGradient>
  <filter id="ba-shadow" x="-40%" y="-30%" width="180%" height="170%">
    <feDropShadow dx="0" dy="6" stdDeviation="7" flood-color="#3c6195" flood-opacity=".18"/>
  </filter>
  <g id="ba-rail">
    <rect width="15" height="112" rx="7" fill="url(#ba-shell)" stroke="#95acc6"/>
    <rect x="5" y="16" width="5" height="80" rx="2.5" fill="#a3b8d1"/>
    <path d="M9 18V94" stroke="#e3eef9" stroke-width="2"/>
    <path d="M5 9H10M5 103H10" stroke="#5d80b2" stroke-width="2" stroke-linecap="round"/>
  </g>
  <g id="ba-rails">
    <rect x="208" y="43" width="12" height="363" rx="6" fill="#7893b2"/>
    <rect x="210" y="61" width="9" height="320" rx="4" fill="#bbcce1"/>
    <use href="#ba-rail" x="201" y="87"/><use href="#ba-rail" x="201" y="243"/>
  </g>
</defs>`

const bed = `
<g aria-hidden="true" pointer-events="none">
  <rect width="620" height="445" fill="#f5f8fd"/>
  <rect width="620" height="445" fill="url(#ba-grid)" opacity=".8"/>
  <rect x="207" y="31" width="206" height="383" rx="26" fill="#9bb2c9" filter="url(#ba-shadow)"/>
  <rect x="213" y="42" width="194" height="350" rx="26" fill="#abc1dc" stroke="#92accb"/>
  <rect x="218" y="47" width="184" height="345" rx="21" fill="url(#ba-sheet)" stroke="#c1d0e3"/>
  <rect x="223" y="53" width="174" height="334" rx="19" fill="none" stroke="#d8e4f3"/>
  <path d="M224 186Q291 181 396 188 M224 255Q302 260 396 254 M224 331Q295 325 396 331" fill="none" stroke="#e5edf8"/>
  <path d="M226 340L251 335 M226 344L240 343 M394 184L376 185 M394 181L364 177 M226 247L249 252" fill="none" stroke="#d6e3f1" stroke-linecap="round"/>
  <path d="M249 64 Q310 57 371 64 Q379 59 378 71 Q385 93 378 116 Q380 128 372 122 Q310 129 248 122 Q239 128 242 116 Q235 93 242 71 Q239 59 249 64Z" fill="#fff" stroke="#c0d1e6" filter="url(#ba-shadow)"/>
  <path d="M244 67L256 75 M375 67L365 75 M244 120L254 111 M375 120L362 111" stroke="#e7eef7" stroke-width="3"/>
  <use href="#ba-rails"/><use href="#ba-rails" transform="translate(620 0) scale(-1 1)"/>
  <rect x="202" y="26" width="216" height="28" rx="12" fill="url(#ba-shell)" stroke="#9ab3cc"/>
  <rect x="236" y="33" width="148" height="12" rx="6" fill="#96b0cd" stroke="white"/>
  <rect x="236" y="36" width="148" height="8" rx="4" fill="#c9d9ed"/>
  <rect x="202" y="383" width="216" height="31" rx="13" fill="url(#ba-shell)" stroke="#93aecb"/>
  <rect x="273" y="393" width="74" height="10" rx="5" fill="#a7bdd7" stroke="#f6fbff"/>
  <path d="M282 398H338" stroke="#d9e6f3" stroke-width="4" stroke-linecap="round"/>
</g>`

const patient = `
<rect x="219" y="56" width="182" height="326" rx="22" fill="transparent"/>
<g class="ba-person" filter="url(#ba-shadow)">
  <g class="ba-body" stroke-linejoin="round" stroke-linecap="round">
    <g class="ba-legs">
      <path d="M276 224Q274 241 281 280L282 341Q294 346 302 340L310 255L318 340Q328 346 338 341L339 280Q346 241 344 224Z" fill="#83b1e7" stroke="#709ed2"/>
      <path d="M283 287L296 289 M337 287L324 289 M309 240L310 255" stroke="#6595ca" fill="none"/>
      <path d="M283 339Q293 342 301 339L300 359Q300 368 289 368Q275 369 279 357Z M337 339Q327 342 319 339L320 359Q320 368 331 368Q345 369 341 357Z" fill="#f5faff" stroke="#b8cce3"/>
      <path d="M284 346L299 347 M336 346L321 347" stroke="#bdd4ef" stroke-width="3"/>
    </g>
    <g class="ba-arms" fill="#efb58f" stroke="#db976f">
      <path d="M264 153Q257 178 258 195L269 224Q270 233 276 235L280 230L279 220L271 192L281 156Z"/>
      <path d="M356 153Q363 178 362 195L351 224Q350 233 344 235L340 230L341 220L349 192L339 156Z"/>
      <path d="M344 209L354 212L352 218L342 215Z" fill="white" stroke="#a6bdda"/>
    </g>
    <g class="ba-shirt">
      <path d="M298 120Q275 122 269 132L261 158L280 164L282 156Q283 187 275 225Q306 235 345 225Q337 188 338 156L340 164L359 158L351 132Q345 122 322 120Z" fill="url(#ba-scrubs)" stroke="#7daae1"/>
      <path d="M280 156L282 141 M338 156L336 141 M282 213L301 211 M342 219L328 216" stroke="#80afe1" fill="none"/>
      <path d="M301 107V120L310 136L319 120V107" fill="#df9d77"/>
      <path d="M296 121L310 139L324 121 M264 154L279 159 M356 154L341 159 M317 154H330" fill="none" stroke="#eff9ff" stroke-width="3"/>
      <path d="M317 157V168L323 171L330 168V157" fill="none" stroke="#78a8df"/>
    </g>
    <g class="ba-head">
      <ellipse cx="310" cy="93" rx="21" ry="6" fill="#e3a27a"/>
      <path d="M292 90Q290 69 310 69Q330 69 328 90L327 99Q323 115 310 115Q297 115 293 99Z" fill="#f4bf9c" stroke="#db9874"/>
      <path d="M292 96Q284 78 296 70Q300 64 311 65Q335 64 328 96L324 85Q310 85 302 80L296 85Z" fill="#334e70"/>
      <path d="M296 76Q302 68 313 70" fill="none" stroke="#567398" stroke-width="2"/>
      <path d="M299 94Q302 96 305 94M315 94Q318 96 321 94" stroke="#724d46" stroke-width="1.5" fill="none"/>
      <path d="M310 96L308 100H310 M306 105Q310 107 314 105" stroke="#bd795e" fill="none"/>
    </g>
  </g>
</g>
<g class="ba-lateral" filter="url(#ba-shadow)" stroke-linejoin="round" stroke-linecap="round">
  <path d="M271 214L306 218Q310 239 284 271L293 340L275 346L247 277Q245 269 251 261Z" fill="#82aee3" stroke="#6999cf"/>
  <path d="M275 343L292 337L300 354Q301 361 294 362L274 364Q265 362 270 356L278 351Z" fill="#f5faff" stroke="#b8cce3"/>
  <path d="M273 212L301 221Q308 239 272 277L281 339L262 345L237 278Q235 271 241 263Z" fill="#96c0ed" stroke="#71a3db"/>
  <path d="M262 343L281 338L286 356Q287 363 280 364L260 366Q251 364 256 358L265 352Z" fill="#fafcff" stroke="#b8cce3"/>
  <path d="M266 349L281 345" stroke="#c6d8ec" stroke-width="3"/>
  <path d="M269 158L240 178Q235 184 242 190L262 185L275 172Z" fill="#e8a97f" stroke="#d99266"/>
  <path d="M269 110L274 130L291 128L284 105Z" fill="#df9d77"/>
  <path d="M274 122Q293 116 300 136L302 191Q305 201 313 226Q285 234 258 218L266 197Q266 188 260 161Q257 142 274 122Z" fill="url(#ba-scrubs)" stroke="#7daae1"/>
  <path d="M273 125Q272 130 282 131" fill="none" stroke="#eff9ff" stroke-width="3"/>
  <path d="M277 154L276 182L249 168Q238 167 238 174Q238 178 244 179L278 198Q290 204 292 191L293 155Z" fill="#f4bf9c" stroke="#db976f"/>
  <path d="M251 169L247 180L253 183L258 172Z" fill="#fff" stroke="#a6bdda"/>
  <path d="M274 159L274 140Q276 128 288 130Q301 132 298 161Z" fill="#aed4fa" stroke="#7daae1"/>
  <path d="M275 155L297 157" stroke="#f2fbff" stroke-width="3"/>
  <path d="M259 85Q260 68 277 69Q298 70 298 91Q298 106 285 110L266 114Q261 114 261 103L256 100L260 94Z" fill="#f4bf9c" stroke="#db9874"/>
  <path d="M259 86Q258 68 273 66Q293 62 300 78Q306 96 288 110L284 103L279 97L274 86L267 80Z" fill="#334e70"/>
  <path d="M270 71Q282 65 292 76" fill="none" stroke="#567398" stroke-width="2"/>
  <ellipse cx="280" cy="96" rx="4" ry="5" fill="#e8a97f"/>
  <path d="M262 93Q265 95 268 93M262 106L265 106" stroke="#945847" fill="none"/>
</g>
<g class="ba-seated" filter="url(#ba-shadow)" stroke-linejoin="round">
  <path d="M363 199L417 194Q431 194 433 207L442 211V222H390V225H442V237L433 242Q431 255 417 255L363 249Z" fill="#82b2ea" stroke="#6f9ace"/>
  <path d="M430 204L445 206Q456 213 446 220L430 219Z M430 243L445 241Q456 234 446 227L430 228Z" fill="#fafcff" stroke="#b8cce3"/>
  <path d="M380 191L410 200Q425 211 410 214L376 206Z M380 256L410 247Q425 236 410 233L376 241Z" fill="#efb58f" stroke="#db976f"/>
  <path d="M347 186Q368 174 395 192L387 211L381 209V238L387 236L395 255Q368 273 347 261Q333 224 347 186Z" fill="url(#ba-scrubs)" stroke="#7ba9d8"/>
  <ellipse cx="367" cy="224" rx="22" ry="19" fill="#efb58f"/>
  <path d="M382 207Q372 214 381 240Q343 251 343 224Q343 197 382 207Z" fill="#334e70"/>
  <path d="M351 231Q346 216 361 211" fill="none" stroke="#52729a" stroke-width="3" stroke-linecap="round"/>
</g>`

const radar = `
<g class="ba-beam" pointer-events="none">
  <path d="M310 31L226 201Q310 239 394 201Z" fill="url(#ba-cone)"/>
  <path d="M310 31L226 201Q310 239 394 201Z" fill="none" stroke="#569eff" stroke-dasharray="3 5"/>
  <g fill="none" stroke="#4787ed">
    <path d="M294 64Q310 73 326 64"/><path d="M288 76Q310 88 332 76"/>
    <path class="ba-wave" d="M281 90Q310 105 339 90"/>
  </g>
</g>
<g transform="translate(310 30)">
  <rect x="-34" y="-23" width="68" height="44" fill="transparent"/>
  <rect x="-28" y="-15" width="56" height="29" rx="10" fill="#fff" stroke="#a2b8d5"/>
  <rect x="-22" y="-10" width="44" height="19" rx="6" fill="#29446b"/>
  <circle cx="-8" r="5" fill="#9ebbe0"/><circle cx="-8" r="3" fill="#355d8c"/>
  <circle cx="8" r="4" fill="currentColor" stroke="#f4f8ff"/>
</g>`

const devices = {
  pose: patient,
  radar,
  nurse: `<g class="ba-arm" filter="url(#ba-shadow)">
    <path d="M409 170L389 151L382 150L377 148Q375 144 381 144L388 145L376 136Q373 131 378 131L392 138L383 128Q380 123 386 124L406 140L416 157Z" fill="#e5a77c" stroke="#bf825b"/>
    <path d="M402 167L416 148L446 166L432 193Z" fill="#67cabb" stroke="#399d94"/>
    <path d="M407 171L421 152" stroke="#dffdf5" stroke-width="3"/>
  </g>`,
  link: `<g transform="translate(215 47)">
    <rect x="-20" y="-20" width="40" height="40" fill="transparent"/>
    <rect x="-12" y="-8" width="24" height="16" rx="5" fill="#395475" stroke="#eff6ff"/>
    <path d="M-6 3V1M-2 3V-1M2 3V-3M6 3V-5" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"/>
  </g>`,
  led: `<g transform="translate(235 398)">
    <circle r="24" fill="transparent"/><rect x="-16" y="-8" width="32" height="16" rx="8" fill="#364f72"/>
    <rect x="-11" y="-4" width="22" height="8" rx="4" fill="currentColor" stroke="#f8ffff"/>
  </g>`,
  badge: `<g transform="translate(386 398)">
    <circle r="24" fill="transparent"/>
    <rect x="-19" y="-13" width="38" height="26" rx="6" fill="#31527e" stroke="#f2f7ff"/>
    <path d="M-7-3Q-5 0-7 3M-2-6Q2 0-2 6M3-8Q9 0 3 8" stroke="#f7faff" stroke-width="2" stroke-linecap="round" fill="none"/>
  </g>`,
}

function pressurePoint(part: string, x: number, y: number, level = 0) {
  return `<g transform="translate(${x} ${y})">
    <circle r="24" fill="transparent"/>
    <circle class="ba-halo" r="22" fill="currentColor" opacity="${level / 400}"/>
    <circle r="17" fill="white" stroke="#c2d4ee"/>
    <circle class="ba-level" r="16" fill="none" stroke="currentColor" stroke-width="3" pathLength="100" stroke-dasharray="${level} 100" transform="rotate(-90)"/>
    <circle class="ba-disc" r="12" fill="currentColor"/>
    <text y="5" text-anchor="middle" fill="white" font-size="14" font-weight="700">${part.toUpperCase()}</text>
    <g class="ba-off"><circle cx="14" cy="-14" r="8" fill="#c52f48" stroke="white" stroke-width="2"/>
      <text x="14" y="-10" text-anchor="middle" fill="white" font-size="12" font-weight="700">!</text></g>
  </g>`
}

function target(part: Part, reading: Reading, side: 'left' | 'right', y: number, guide: string, art: string) {
  const icon =
    icons[part] ??
    `<text y="5" stroke="none" fill="currentColor" font-size="15" text-anchor="middle" font-weight="700">${part.toUpperCase()}</text>`
  return `<g class="ba-target" data-part="${part}" role="button" tabindex="0" focusable="true"
      aria-label="${reading.name}, ${reading.value}" data-tone="${reading.tone}" data-view="${reading.view ?? ''}">
    <path class="ba-guide" d="${guide}" pointer-events="none"/>
    <g transform="translate(${side === 'left' ? 37 : 478} ${y})">
      <rect class="ba-focus" x="-23" y="-26" width="158" height="52" rx="12"/>
      <g class="ba-icon" stroke-linecap="round" stroke-linejoin="round" fill="none" stroke="currentColor" stroke-width="1.8">
        <circle r="16" fill="#fff" stroke="#d3e0f2" stroke-width="1"/>
        ${icon}
      </g>
      <g class="ba-copy" transform="translate(24 0)">
        <text class="ba-name" y="-3">${reading.name}</text>
        <text class="ba-value" y="15">${reading.value}</text>
      </g>
    </g>
    ${art}
  </g>`
}

/** One detailed view is mounted at a time. The SVG groups are the interaction targets. */
export function bedArt(b: Bed, node: NodeInfo | undefined): string {
  const r = readings(b, node)
  return `<svg class="bed-art" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 620 445"
      role="group" aria-label="Vista superior do leito e componentes interativos">
    ${definitions}
    ${bed}
    ${target('link', r.link, 'left', 47, 'M164 47H203', devices.link)}
    ${target('radar', r.radar, 'right', 47, 'M455 47H437L408 16H349L338 27', devices.radar)}
    ${target('nurse', r.nurse, 'right', 222, 'M455 222H439L418 193', devices.nurse)}
    ${target('pose', r.pose, 'left', 222, 'M164 222H192L209 214H230', devices.pose)}
    ${target('led', r.led, 'left', 398, 'M164 398H219', devices.led)}
    ${target('badge', r.badge, 'right', 398, 'M455 398H404', devices.badge)}
    ${sensors
      .map((key, i) => {
        const left = i % 2 === 0
        const x = left ? 245 : 375
        const y = i < 2 ? 138 : 306
        return target(
          key,
          r[key],
          left ? 'left' : 'right',
          y,
          `M${left ? 164 : 455} ${y}H${x}`,
          pressurePoint(key, x, y, r[key].level),
        )
      })
      .join('')}
  </svg>`
}

/** Patch live values in place to preserve focus and the current animation cycle. */
export function updateArt(el: HTMLElement, b: Bed, node: NodeInfo | undefined): void {
  const values = readings(b, node)
  const art = el.matches('.bed-art') ? el : el.querySelector('.bed-art')
  art?.querySelectorAll<SVGGElement>('[data-part]').forEach((group) => {
    const reading = values[group.dataset.part as Part]
    if (group.dataset.tone !== reading.tone) group.dataset.tone = reading.tone
    if (group.dataset.view !== (reading.view ?? '')) group.dataset.view = reading.view ?? ''
    const value = group.querySelector('.ba-value')!
    if (value.textContent !== reading.value) {
      value.textContent = reading.value
      group.setAttribute('aria-label', reading.name + ', ' + reading.value)
      const level = reading.level ?? 0
      group.querySelector('.ba-level')?.setAttribute('stroke-dasharray', level + ' 100')
      group.querySelector('.ba-halo')?.setAttribute('opacity', String(level / 400))
    }
  })
}
