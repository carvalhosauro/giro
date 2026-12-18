const bundle = await Bun.build({ entrypoints: ['src/app.ts'], target: 'browser', minify: true })
if (!bundle.success) throw new AggregateError(bundle.logs, 'Falha no build')
const fonts = await Promise.all(
  ['Regular', 'Medium', 'Bold'].map(async (variant, i) => {
    const bytes = await Bun.file('fonts/RedHatText-' + variant + '.otf').arrayBuffer()
    return (
      '@font-face{font-family:Giro; font-weight:' +
      [400, 500, 700][i] +
      ';font-display:swap;src:url(data:font/otf;base64,' +
      Buffer.from(bytes).toString('base64') +
      ')}'
    )
  }),
)
const styles = await Promise.all(
  ['app', 'bed-art', 'cleaning', 'faults', 'evaluation'].map((name) =>
    Bun.file('src/' + name + '.css').text(),
  ),
)
const license = await Bun.file('fonts/LICENSE').text()
await Bun.write('dist/app.css', ['/*! ' + license + ' */', ...fonts, ...styles].join('\n'))
await Bun.write('dist/app.js', bundle.outputs[0])
