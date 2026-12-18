// Isometric bed shared by the sign-in scene and the ward map.
function block(
  x: number,
  y: number,
  z: number,
  w: number,
  d: number,
  h: number,
  top: string,
  front: string,
  side: string,
) {
  return `<g transform="translate(${x - y} ${(x + y) * 0.42 - z})" stroke-linejoin="round" stroke-width="1">
    <path d="M0 0l${-d} ${d * 0.42} ${w} ${w * 0.42}v${h}l${-w} ${-w * 0.42}v${-h}" fill="${front}" stroke="${front}"/>
    <path d="M${w} ${w * 0.42}l${-d} ${d * 0.42}v${h}l${d} ${-d * 0.42}z" fill="${side}" stroke="${side}"/>
    <path transform="matrix(1 .42 -1 .42 0 0)" d="M0 0H${w}V${d}H0Z" fill="${top}" stroke="${top}"/></g>`
}
function rail(x: number, y: number, w: number, d: number, z: number) {
  const white = ['#fff', '#e8effc', '#b3c6ed'] as const
  return (
    block(x, y, z, w, d, 28, ...white) +
    block(x, y, z + 2, w, d, 4, '#c9dcff', '#8fadf2', '#799ceb') +
    block(x + 2, y + 2, z + 2.4, w - 4, d - 4, 0, '#fff', '#fff', '#fff')
  )
}
export function illustration(hero = false, occupied = false) {
  const wheel = (x: number, y: number) =>
    `<g transform="translate(${x - y} ${(x + y) * 0.42 - 9})"><path d="M0 -18V-2" stroke="#8fa7da" stroke-width="10"/><ellipse rx="9" ry="12" fill="#435c97" transform="rotate(-20)"/><ellipse cx="-2" rx="7" ry="11" fill="#7088bf" transform="rotate(-20)"/><ellipse cx="-2" rx="3" ry="5" fill="#c8d9ff" transform="rotate(-20)"/></g>`
  return `<svg class="iso" aria-hidden="true" viewBox="${hero ? '-210 -206 500 425' : '-119 -108 355 265'}" fill="none">
    ${
      hero
        ? `<g stroke="#b3cdf7" stroke-width="1" opacity=".6" transform="matrix(1 .42 -1 .42 50 -14)">
      ${Array.from({ length: 19 }, (_, i) => `<path d="M${i * 35 - 315} -315v630 M-315 ${i * 35 - 315}h630"/>`).join('')}</g>
      <g transform="translate(107 -162) skewY(23)">
        <rect width="136" height="95" rx="14" fill="#bfd4fb" x="6" y="-4"/><rect width="136" height="95" rx="14" fill="white"/>
        <rect x="8" y="8" width="120" height="79" rx="8" fill="#17418c"/>
        <path d="M14 49h18l5-8 5 8h8l6-31 8 54 6-23h11l5-10 5 10h30" stroke="#55f0d2" stroke-width="3" stroke-linejoin="round"/>
        <path d="M17 74h30m7 0h11" stroke="#7aaef9" stroke-width="4" stroke-linecap="round"/>
      </g>
      <g transform="translate(-129 -16)" stroke-linecap="round">
        <path d="M-26 36L0 26l26 10M0 26v-146h-22m22 0h22" stroke="#7c9dda" stroke-width="5"/>
        <path d="M-19-120v17" stroke="#6794d8" stroke-width="3"/>
        <rect x="-31" y="-108" width="24" height="42" rx="6" fill="#fcffff" stroke="#acc6f7" stroke-width="2"/>
        <rect x="-27" y="-92" width="16" height="22" rx="4" fill="#55cdbc"/>
        <path d="M-19-66v26q0 32 35 32h46" stroke="#61bdc4" stroke-width="2"/>
      </g>`
        : ''
    }
    <path transform="matrix(1 .42 -1 .42 0 6)" d="M0 0h220v110H0z" stroke="#4672ae" stroke-width="17" stroke-linejoin="round" fill="#4672ae" opacity=".12"/>
    ${wheel(32, 20) + wheel(177, 20) + wheel(32, 86) + wheel(177, 86)}
    ${block(21, 13, 31, 171, 81, 12, '#a5bced', '#7797d3', '#537bca')}
    ${block(69, 26, 57, 78, 54, 27, '#c2d7ff', '#9cb8e9', '#799adb')}
    ${block(0, 0, 62, 216, 108, 12, '#eef6ff', '#bcd1f9', '#95b5ee')}
    ${rail(0, 0, 10, 108, 109)}
    ${block(10, 2, 78, 196, 104, 16, '#fff', '#e5eeff', '#d6e2fd')}
    <g transform="matrix(1 .42 -1 .42 0 -80)">
      <rect x="13" y="14" width="46" height="84" rx="14" fill="#dfe9fc"/>
      <rect x="12" y="11" width="44" height="84" rx="12" fill="#fafcff" stroke="#e3edfc" stroke-width="2"/>
      ${occupied ? '<path d="M46 54H144" stroke="#598dec" stroke-width="42" stroke-linecap="round"/><circle cx="36" cy="54" r="18" fill="#704f52"/><circle cx="41" cy="54" r="15" fill="#f8b887"/>' : ''}
    </g>
    ${block(71, 0, 82, 128, 108, 17, 'var(--cover,#83aeff)', 'var(--fold,#588cec)', '#628cec')}
    ${block(68, 0, 84, 17, 109, 19, '#dae8ff', '#bfd5ff', '#a3c1f9')}
    ${
      hero
        ? [102, 165]
            .map((x) =>
              [26, 80]
                .map(
                  (y) => `<g transform="translate(${x - y} ${(x + y) * 0.42 - 84}) scale(1 .68)">
      <circle r="19" fill="#386ee7" opacity=".22"/><circle r="12" fill="#fff" opacity=".55"/><circle r="7" stroke="white" stroke-width="2" fill="#255eef"/></g>`,
                )
                .join(''),
            )
            .join('')
        : ''
    }
    ${rail(18, 106, 74, 6, 91) + rail(105, 106, 74, 6, 91)}
    ${rail(207, 0, 9, 108, 95)}
    <path d="M-71 -16l46 19M16 20l45 19" stroke="#8eabe0" stroke-width="5" stroke-linecap="round"/>
    <g transform="translate(148 29) skewY(-23)"><rect width="29" height="13" rx="4" fill="#416ebe"/><circle cx="7" cy="6" r="3" fill="#6bffdb"/><path d="M13 6h10" stroke="#eee" stroke-width="2"/></g>
    ${
      hero
        ? `<g stroke="#245eea" stroke-width="6" stroke-linecap="round" transform="translate(5 -120)">
      <path d="M-38 -30Q0 -62 38 -30M-25 -16Q0 -37 25 -16M-12 -3Q0 -13 12 -3"/>
      <circle cy="10" r="5" fill="#245eea" stroke="none"/></g>`
        : ''
    }
  </svg>`
}
