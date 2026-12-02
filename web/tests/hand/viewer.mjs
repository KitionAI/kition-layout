// UI-K7 through the development host. Each case opens a fresh read-only layout.
import '../platform.mjs'
import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const only = process.argv[3]
const fixture = fileURLToPath(new URL('../../../conformance/check-overset.klayout', import.meta.url))
const server = await createServer({ configFile: fileURLToPath(new URL('../../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = 'http://127.0.0.1:' + server.httpServer.address().port
const browser = await ({ chromium, webkit }[which]).launch()

async function open() {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  page.setDefaultTimeout(15000)
  if (which === 'chromium') await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin })
  await page.route('**/sample/Sample.klayout', (route) => route.fulfill({ path: fixture }))
  await page.addInitScript(() => {
    window.viewerEvents = []
    const post = MessagePort.prototype.postMessage
    MessagePort.prototype.postMessage = function (message, ...args) {
      if (['document/saved', 'replica/changed', 'host/notify', 'files/write', 'host/write', 'host/create', 'host/pick'].includes(message?.method)) window.viewerEvents.push(message.method)
      return post.call(this, message, ...args)
    }
  })
  await page.goto(origin + '/dev.html?role=viewer&locale=en-US&replica=1')
  const kit = page.frameLocator('#kit')
  const app = kit.locator('.kui-app[data-ready="true"][data-view-only="true"]')
  await app.waitFor()
  const surface = kit.getByTestId('kit-canvas-surface')
  const workspace = kit.locator('[data-testid="layout-workspace"][data-view]')
  await workspace.waitFor()
  const inspect = () => page.evaluate(async () => (await window.devHost.connection().ai.inspect()).details)
  const view = () => workspace.getAttribute('data-view')
  const point = async (x, y) => {
    const spread = (await inspect()).canvas.spreads[0]
    const [zoom, left, top] = (await view()).split(' ').map(Number)
    const box = await surface.boundingBox()
    return [box.x + (spread.x + x - left) * zoom, box.y + (spread.y + y - top) * zoom]
  }
  return { page, kit, app, surface, view, point, inspect }
}

const cases = {
  async input({ page, kit, app, surface, point, inspect, view }) {
    const doc = await inspect()
    const story = doc.stories.find((s) => s.preview.startsWith('A long programme'))
    const headline = doc.spreads[0].items.find((item) => item.story === doc.stories.find((s) => s.preview === 'Spring concert').id)
    assert.ok(story.length > story.preview.length)
    const read = await page.evaluate(async (id) => {
      const { ai } = window.devHost.connection()
      const spec = (await ai.commands('story.get')).find((c) => c.id === 'story.get')
      const answer = await ai.run([{ command: 'story.get', params: { story: id } }], false)
      return { mutates: spec.mutates, text: answer.completed[0].result.text }
    }, story.id)
    assert.equal(read.mutates, false)
    assert.equal(read.text, 'A long programme note that does not fit its small frame. '.repeat(20))
    assert.equal(await kit.locator('[role="dialog"], .kui-toast').count(), 0)
    for (const path of ['live', 'draft', 'batch']) {
      await assert.rejects(page.evaluate(async (path) => {
        const connection = window.devHost.connection()
        if (path === 'batch') return connection.model.batch({ ops: [{ op: 'set', target: 'layout', field: 'title', value: 'changed' }] })
        const steps = [{ command: 'frame.add', params: { rect: [10, 10, 30, 30] } }]
        return connection.ai.run(steps, false, { draft: path === 'draft' })
      }, path), /read.only/i)
    }
    const at = await point(100, 90)
    await page.mouse.click(...at)
    await kit.getByTestId('layout-status-size').waitFor()
    assert.deepEqual((await inspect()).selection.items, [headline.id])
    await page.mouse.dblclick(...at)
    await page.keyboard.type('typed')
    assert.equal((await inspect()).selection.text, null)
    assert.equal(await kit.locator('.kui-text-sink').count(), 0)
    await app.focus()
    await page.keyboard.press('ControlOrMeta+c')
    if (which === 'chromium') await page.waitForFunction(async () => (await navigator.clipboard.readText()) === 'Spring concert')
    await page.keyboard.press('ControlOrMeta+x')
    assert.equal(await kit.locator('.kui-toast, [role="dialog"]').count(), 0)
    for (const key of ['ControlOrMeta+v', 'Delete', 'Backspace', 'ArrowRight', 'ControlOrMeta+d', 'ControlOrMeta+k', 'ControlOrMeta+b', 'ControlOrMeta+s']) await page.keyboard.press(key)
    await surface.evaluate((node) => {
      const data = new DataTransfer()
      data.items.add(new File(['extra'], 'extra.txt', { type: 'text/plain' }))
      node.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: data }))
      data.setData('text/plain', 'extra')
      node.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: data }))
    })
    await page.keyboard.press('ControlOrMeta+2')
    await kit.locator('[data-testid="layout-workspace"][data-view^="2 "]').waitFor()
    const drag = await point(300, 110)
    const before = await view()
    await page.mouse.move(...drag)
    await page.mouse.down()
    await page.mouse.move(drag[0] + 80, drag[1] + 40, { steps: 6 })
    await page.mouse.up()
    assert.notEqual(await view(), before, 'drag pans even over an object')
    const now = await inspect()
    assert.deepEqual(now.spreads, doc.spreads)
    assert.deepEqual(now.stories, doc.stories)
    assert.equal(await kit.locator('[role="dialog"]').count(), 0)
  },

  async menus({ page, kit, app, point, inspect }) {
    const row = (id) => kit.getByTestId('layout-context-row-' + id)
    await page.mouse.click(...await point(100, 90), { button: 'right' })
    const menu = kit.getByTestId('layout-context-object')
    await menu.waitFor()
    assert.equal(await menu.getByRole('menuitem').count(), 2)
    await row('edit.copy').click()
    if (which === 'chromium') await page.waitForFunction(async () => (await navigator.clipboard.readText()) === 'Spring concert')
    await page.mouse.click(...await point(580, 400), { button: 'right' })
    await row('kit:view.fitPage').waitFor()
    for (const id of ['edit.paste', 'edit.pasteInPlace', 'kit:view.snapToGuides', 'guide.deleteAll']) assert.equal(await row(id).count(), 0)
    await row('edit.selectAll').click()
    await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect()).details.selection.items.length === 3)
    await kit.getByTestId('layout-ruler-x').click({ button: 'right' })
    await row('kit:view.unit.mm').click()
    assert.equal(await kit.getByTestId('layout-ruler-x').getAttribute('data-unit'), 'mm')
    await kit.getByTestId('layout-page-0').click({ button: 'right' })
    await row('kit:view.fitSpread').click()
    const layer = (await inspect()).layers[0].id
    await kit.getByTestId('layout-layer-' + layer).click({ button: 'right' })
    await row('layer.selectItems').click()
    await app.focus()
    await page.keyboard.press('ControlOrMeta+Shift+p')
    await kit.getByTestId('layout-palette-field').fill('Delete')
    assert.equal(await kit.getByTestId('layout-palette-item').count(), 0)
    await page.keyboard.press('Escape')
    await page.keyboard.press('ControlOrMeta+j')
    await kit.getByTestId('layout-dialog').waitFor()
  },

  async panels({ page, kit, app }) {
    await kit.getByTestId('layout-spread-0').click()
    await kit.getByTestId('layout-size-original').click()
    await kit.getByTestId('layout-layers').waitFor()
    for (const id of ['layout-new-parent', 'layout-add-page', 'layout-pages-menu', 'layout-page-parent', 'layout-delete-page', 'layout-page-up', 'layout-document-setup', 'layout-duplicate-spread', 'layout-new-size', 'layout-delete-size', 'layout-new-layer', 'layout-layer-options', 'layout-layer-down', 'layout-delete', 'layout-group', 'layout-dock-tab-properties', 'layout-dock-tab-styles', 'layout-dock-tab-swatches']) {
      assert.equal(await kit.getByTestId(id).count(), 0, id)
    }
    assert.equal(await kit.locator('[data-kit-ui-id^="tool:"], .layout-panel input, .layout-panel select, .layout-panel [draggable="true"], [data-testid*="-visibility-"], [data-testid*="-lock-"]').count(), 0)
    await kit.getByTestId('layout-dock-tab-links').click()
    await kit.getByTestId('layout-links').waitFor()
    assert.equal(await kit.getByTestId('layout-place-image').count(), 0)
    await app.focus()
    await page.keyboard.press('ControlOrMeta+f')
    await kit.locator('.kui-find-host input').first().waitFor()
  },
}

try {
  assert.ok(!only || Object.hasOwn(cases, only), 'unknown viewer case')
  for (const [name, check] of Object.entries(cases)) {
    if (only && only !== name) continue
    const e = await open()
    const version = () => e.page.evaluate(() => window.devHost.files.get('Sample.klayout').version)
    const before = await version()
    await check(e)
    assert.equal(await version(), before)
    assert.equal(await e.page.evaluate(() => window.devHost.changes.some((change) => change.dirty)), false)
    assert.deepEqual(await e.app.evaluate(() => window.viewerEvents), [])
    await e.page.close()
    console.log(which, name, 'passed')
  }
} finally {
  await browser.close()
  await server.close()
}
