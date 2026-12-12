// An IDML package opens as an import and is saved as a Kition layout (Y8), through the development
// host: node tests/save-as-layout.mjs [chromium|webkit]. File › Save as Kition Layout writes a
// .klayout beside the package and asks the host to open it in this tab; a .klayout open has no
// such row. Needs the engine built into public/ (pnpm engine).
import './platform.mjs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(15000)
await page.addInitScript(() => {
  window.notices = []
  const post = MessagePort.prototype.postMessage
  MessagePort.prototype.postMessage = function (msg, ...args) {
    if (msg?.method === 'host/notify') window.notices.push(msg.params)
    return post.call(this, msg, ...args)
  }
})
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${which} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const kit = page.frameLocator('#kit')
const ready = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
const run = async (command, params = {}) => (await page.evaluate(async (step) => window.devHost.connection().ai.run([step], false, { origin: 'system' }), { command, params })).completed[0]?.result
try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=en-US&open=1`)
  await ready()
  await kit.getByTestId('layout-menu-File').click()
  step('a .klayout open has no Save as Kition Layout', (await kit.getByTestId('layout-control-file.saveAsLayout').count()) === 0)
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  // Y6: text in a font this computer lacks; the layout opened again says so.
  await page.evaluate(async () =>
    window.devHost.connection().ai.run(
      [
        { command: 'frame.add', params: { frame: { x: 100, y: 100, width: 200, height: 100 }, content: 'text', text: 'From a package', caret: false } },
        { command: 'edit.selectAll', params: {} },
        { command: 'text.char', params: { attrs: { fontFamily: 'Nonexistent Sans' } } },
      ],
      false,
      { origin: 'system' },
    ),
  )
  const exported = await run('file.export', { format: 'idml' })
  const idml = exported?.data ?? exported?.base64
  step('the layout exports as IDML', typeof idml === 'string' && idml.length > 0)
  await page.evaluate((base64) => window.devHost.open('Packages/Spring.idml', Uint8Array.from(atob(base64), (c) => c.charCodeAt(0)).buffer), idml)
  await ready()
  const kitFrame = await (await page.$('#kit')).contentFrame()
  step('a missing font is told when the layout opens', await until(async () => kitFrame.evaluate(() => (window.notices ?? []).some((n) => n.level === 'warning' && n.title.includes('Nonexistent Sans')))))
  await kit.getByTestId('layout-menu-File').click()
  const row = kit.getByTestId('layout-control-file.saveAsLayout')
  step('File › Save as Kition Layout is there for the package', await until(async () => (await row.count()) === 1))
  await row.click()
  step('the layout is written beside the package', await until(async () => page.evaluate(() => window.devHost.files.has('Packages/Spring.klayout'))))
  const head = await page.evaluate(() => Array.from(new Uint8Array(window.devHost.files.get('Packages/Spring.klayout').bytes.slice(0, 2))))
  step('as a .klayout (a ZIP)', head[0] === 0x50 && head[1] === 0x4b, JSON.stringify(head))
  step('and the host is asked to open it in this tab', await until(async () => page.evaluate(() => window.devHost.opens.some((o) => o.method === 'host/open' && o.params.link?.path === '/Packages/Spring.klayout' && o.params.placement === 'tab'))))
} finally {
  await browser.close()
  await server.close()
}
if (failures) process.exit(1)
console.log(`${which}: save as layout passed`)
