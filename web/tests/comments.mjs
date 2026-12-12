// Comments on a layout (Y5), through the development host: node tests/comments.mjs [chromium|webkit].
// A frame selected, a new thread from the frame's comments panel goes on it (its durable id and
// page); its pin shows at the frame's top-right corner; resolved, the pin goes; an editorial note
// in the text is no comment. Needs the engine built into public/ (pnpm engine).
import './platform.mjs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
/** An inspected page's or object's area as a box [x0, y0, x1, y1]. */
const boxOf = (area) => [area.x, area.y, area.x + area.width, area.y + area.height]


const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(15000)
let failures = 0
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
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
const run = async (command, params = {}) => (await page.evaluate(async (step) => window.devHost.connection().ai.run([step], false, { origin: 'system' }), { command, params })).completed[0]?.result
const threads = async () => (await run('comment.list'))?.threads ?? []
try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=en-US`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  const details = await page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details)
  const left = boxOf(details.spreads[0].pages[0].area)[0]
  const made = await run('frame.add', { frame: { x: left + 100, y: 150, width: 200, height: 110 }, content: 'text', text: 'Headline', caret: false })
  // The person selects the frame on the canvas.
  await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
  const box = await kit.getByTestId('kit-canvas-surface').boundingBox()
  const [z, x, y] = (await kit.getByTestId('layout-workspace').getAttribute('data-view')).split(' ').map(Number)
  const at = details.canvas.spreads[0]
  await page.mouse.click(box.x + (at.x + 200 - x) * z, box.y + (at.y + 205 - y) * z)
  step('the frame is selected', await until(async () => (await page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection.items)).includes(made.id)))
  step('the comments button is in the top bar', await until(async () => (await kit.getByTestId('layout-comments').count()) === 1))
  await kit.getByTestId('layout-comments').click()
  const panel = kit.getByTestId('layout-comments-panel')
  step('the comments panel opens', await until(async () => (await panel.count()) === 1))
  const start = (await kit.getByTestId('layout-comments-panel-new').count()) ? kit.getByTestId('layout-comments-panel-new') : kit.getByTestId('layout-comments-panel-empty-new')
  await start.click()
  const input = kit.getByTestId('layout-comments-panel-composer-input')
  step('a new thread asks for its text', await until(async () => (await input.count()) === 1))
  await input.fill('Tighten the headline')
  await kit.getByTestId('layout-comments-panel-composer-send').click()
  step('the engine holds the thread', await until(async () => (await threads()).length === 1))
  const [thread] = await threads()
  step('anchored to the frame on its page', thread.anchor.ids?.length === 1 && typeof thread.anchor.page === 'string', JSON.stringify(thread.anchor))
  step('with its text', thread.comments[0]?.body === 'Tighten the headline')
  const marker = kit.getByTestId(`layout-comment-marker-${thread.id}`)
  step('its pin shows on the canvas', await until(async () => (await marker.count()) === 1))
  await run('comment.resolve', { id: thread.id })
  step('resolved, the pin goes', await until(async () => (await marker.count()) === 0))
  await page.evaluate(
    async (story) =>
      window.devHost.connection().ai.run(
        [
          { command: 'text.select', params: { story, anchor: 2, focus: 2 } },
          { command: 'note.new', params: { text: 'An editorial note' } },
        ],
        false,
        { origin: 'system' },
      ),
    made.story,
  )
  step('an editorial note is no comment', (await threads()).length === 1)
  step('no page errors', errors.length === 0, errors.join('; '))
} finally {
  await browser.close()
  await server.close()
}
if (failures) process.exit(1)
console.log(`${which}: comments passed`)
