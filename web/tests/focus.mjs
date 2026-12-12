// Escape cancels first: in Menus, with the rulers showing, it ends a pen path in progress or
// clears the selection, and an Escape with nothing to cancel changes nothing (the editor stays in
// Menus, the rulers stay).
// node tests/focus.mjs [chromium|webkit]
import './platform.mjs'
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
/** An inspected page's or object's area as a box [x0, y0, x1, y1]. */
const boxOf = (area) => [area.x, area.y, area.x + area.width, area.y + area.height]


const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
const kit = page.frameLocator('#kit')
const app = kit.locator('.kui-app')
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
const agent = (steps) => page.evaluate(async (list) => window.devHost.connection().ai.run(list, false, { origin: 'system' }), steps)
const one = async (command, params = {}) => (await agent([{ command, params }])).completed[0]?.result
const selected = async () => (await details()).selection?.items?.length ?? 0
const mode = () => app.getAttribute('data-mode')
const until = async (name, check) => {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    if (await check().catch(() => false)) {
      console.log(`PASS ${which} ${name}`)
      return
    }
    await page.waitForTimeout(100)
  }
  assert.fail(`${which} ${name}`)
}

try {
  await page.goto(`${origin}/dev.html?locale=en-US`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60_000 })
  await page.waitForTimeout(800)
  await until('the editor shows Menus', async () => (await mode()) === 'menus')
  await until('the rulers show', async () => (await kit.locator('.layout-ruler').count()) === 2)
  await app.focus()
  await page.keyboard.press('ControlOrMeta+r')
  await until('hiding rulers removes both rulers and their corner', async () => (await kit.locator('.layout-ruler, .layout-ruler-corner').count()) === 0)
  const frameBox = await kit.locator('.layout-canvas-frame').boundingBox()
  const canvasBox = await kit.getByTestId('layout-canvas-region').boundingBox()
  assert.ok(Math.abs(canvasBox.x - frameBox.x) < 2 && Math.abs(canvasBox.y - frameBox.y) < 2, 'the canvas occupies the ruler tracks')
  await page.keyboard.press('ControlOrMeta+r')
  await until('the rulers return', async () => (await kit.locator('.layout-ruler').count()) === 2)
  const region = await kit.getByTestId('layout-canvas-region').boundingBox()

  // A pen path in progress is cancelled by Escape.
  await app.focus()
  await page.keyboard.press('p')
  await until('P picks the pen', async () => (await details()).tool === 'pen')
  await page.mouse.click(region.x + region.width * 0.45, region.y + region.height * 0.1)
  await page.mouse.click(region.x + region.width * 0.55, region.y + region.height * 0.12)
  await until('the pen path has started', async () => (await selected()) === 1)
  // The editor's state follows the engine's answer to the click a moment later.
  await page.waitForTimeout(300)
  await page.keyboard.press('Escape')
  await until('Escape ends the pen path', async () => (await selected()) === 0)
  assert.equal(await mode(), 'menus', 'an Escape that ended a path leaves the editor in Menus')
  console.log(`PASS ${which} an Escape that ended a path stays in Menus`)

  // Back to the selection tool; then a selection is something to cancel.
  await page.keyboard.press('v')
  await until('V picks the selection tool', async () => (await details()).tool === 'selection')
  const box = boxOf((await details()).spreads[0].pages[0].area)
  const frame = await one('frame.add', { frame: { x: box[0] + 60, y: box[1] + 60, width: 100, height: 50 }, content: 'graphic' })
  await kit.getByTestId(`layout-object-name-${frame.id}`).click()
  await until('a click on its row in Layers selects a frame', async () => JSON.stringify((await details()).selection.items) === JSON.stringify([frame.id]))
  // The editor's state follows the engine's answer to the click a moment later.
  await page.waitForTimeout(300)
  await app.focus()
  await page.keyboard.press('Escape')
  await until('Escape clears the selection', async () => (await selected()) === 0)
  assert.equal(await mode(), 'menus', 'an Escape that cleared the selection leaves the editor in Menus')
  console.log(`PASS ${which} an Escape that cleared the selection stays in Menus`)

  // Nothing left to cancel: Escape changes nothing.
  await page.keyboard.press('Escape')
  await page.waitForTimeout(300)
  assert.equal(await mode(), 'menus', 'an Escape with nothing to cancel leaves the editor in Menus')
  await until('the rulers still show', async () => (await kit.locator('.layout-ruler').count()) === 2)
  assert.deepEqual(errors, [])
  console.log(`PASS ${which} no page errors`)
} finally {
  await browser.close()
  await server.close()
}
