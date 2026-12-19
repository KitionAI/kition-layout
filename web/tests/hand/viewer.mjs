// UI-K7 through the development host. Each case opens a fresh read-only layout.
import '../platform.mjs'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const only = process.argv[3]
const server = await createServer({ configFile: fileURLToPath(new URL('../../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = 'http://127.0.0.1:' + server.httpServer.address().port
const browser = await ({ chromium, webkit }[which]).launch()

async function open(fixture) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  page.setDefaultTimeout(15000)
  if (which === 'chromium') await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin })
  if (fixture) {
    const path = fileURLToPath(new URL('../../../conformance/' + fixture + '.klayout', import.meta.url))
    await page.route('**/sample/Sample.klayout', (route) => route.fulfill({ path }))
  }
  await page.addInitScript(() => {
    window.viewerEvents = []
    const post = MessagePort.prototype.postMessage
    MessagePort.prototype.postMessage = function (message, ...args) {
      if (['document/saved', 'kdmState/changed', 'host/kdmStateWrite', 'host/notify', 'files/write', 'files/create', 'files/pick', 'host/write', 'host/create', 'host/pick'].includes(message?.method)) window.viewerEvents.push(message.method)
      return post.call(this, message, ...args)
    }
  })
  await page.goto(origin + '/dev.html?role=viewer&locale=en-US&kdm-state=1')
  const kit = page.frameLocator('#kit')
  const app = kit.locator('.kui-app[data-ready="true"][data-view-only="true"]')
  await app.waitFor()
  const surface = kit.getByTestId('kit-canvas-surface')
  const workspace = kit.locator('[data-testid="layout-workspace"][data-view]')
  await workspace.waitFor()
  const inspect = () => page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details)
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
    // story.get belongs to the editor. Check the command on the same fixture in the editor's catalogue.
    const engine = await import('../../public/engine/kition_layout_kit.js')
    engine.initSync({ module: readFileSync(new URL('../../public/engine/kition_layout_kit_bg.wasm', import.meta.url)) })
    const viewer = engine.LayoutDocument.open('Sample.klayout', readFileSync(new URL('../../../conformance/check-overset.klayout', import.meta.url)))
    try {
      const spec = JSON.parse(viewer.commands()).find((c) => c.id === 'story.get')
      assert.equal(spec.mutates, false)
    } finally {
      viewer.free()
    }
    const text = await page.evaluate(async (id) => {
      const { ai } = window.devHost.connection()
      const answer = await ai.run([{ command: 'story.get', params: { story: id } }], false, { origin: 'system' })
      return answer.completed[0].result.text
    }, story.id)
    assert.equal(text, 'A long programme note that does not fit its small frame. '.repeat(20))
    assert.equal(await kit.locator('[role="dialog"], .kui-toast').count(), 0)
    for (const path of ['live', 'draft', 'batch']) {
      await assert.rejects(page.evaluate(async (path) => {
        const connection = window.devHost.connection()
        if (path === 'batch') return connection.model.batch({ ops: [{ op: 'set', target: 'layout', field: 'title', value: 'changed' }] })
        const steps = [{ command: 'frame.add', params: { frame: { x: 10, y: 10, width: 20, height: 20 } } }]
        return connection.ai.run(steps, false, { draft: path === 'draft' })
      }, path), /read.only/i)
    }
    const at = await point(100, 90)
    await page.mouse.click(...at)
    await kit.getByTestId('layout-status-size').waitFor()
    assert.deepEqual((await inspect()).selection.items, [headline.id])
    await page.mouse.dblclick(...at)
    await page.keyboard.type('typed')
    assert.equal((await inspect()).selection.text, undefined)
    assert.equal(await kit.locator('.kui-text-sink, .layout-paste-catcher').count(), 0)
    await app.focus()
    await page.keyboard.press('ControlOrMeta+c')
    if (which === 'chromium') await page.waitForFunction(async () => (await navigator.clipboard.readText()) === 'Spring concert')
    await page.keyboard.press('ControlOrMeta+x')
    assert.equal(await kit.locator('.kui-toast, [role="dialog"]').count(), 0)
    for (const key of ['ControlOrMeta+v', 'Delete', 'Backspace', 'ArrowRight', 'ControlOrMeta+d', 'ControlOrMeta+k', 'ControlOrMeta+b', 'ControlOrMeta+s']) await page.keyboard.press(key)
    const canceled = await surface.evaluate((node) => {
      const data = new DataTransfer()
      data.items.add(new File(['extra'], 'extra.txt', { type: 'text/plain' }))
      const drop = new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: data })
      node.dispatchEvent(drop)
      data.setData('text/plain', 'extra')
      const paste = new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: data })
      const cut = new ClipboardEvent('cut', { bubbles: true, cancelable: true })
      node.dispatchEvent(paste)
      node.dispatchEvent(cut)
      return [drop.defaultPrevented, paste.defaultPrevented, cut.defaultPrevented]
    })
    assert.deepEqual(canceled, [true, true, true])
    await page.keyboard.press('ControlOrMeta+2')
    await kit.locator('[data-testid="layout-workspace"][data-view^="2 "]').waitFor()
    const drag = await point(300, 230)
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
    await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection.items.length === 3)
    await kit.getByTestId('layout-ruler-x').click({ button: 'right' })
    await row('kit:view.unit.mm').click()
    await kit.locator('[data-testid="layout-ruler-x"][data-unit="mm"]').waitFor()
    await kit.getByTestId('layout-page-0').click({ button: 'right' })
    await row('kit:view.fitSpread').click()
    const layer = (await inspect()).layers[0].id
    await kit.getByTestId('layout-layer-' + layer).click({ button: 'right' })
    await row('layer.selectItems').click()
    await app.focus()
    await page.keyboard.press('ControlOrMeta+Shift+p')
    await kit.getByTestId('layout-palette-field').fill('Delete')
    assert.equal(await kit.getByTestId('layout-palette-item').count(), 0)
    await kit.getByTestId('layout-palette-field').fill('Properties')
    assert.equal(await kit.getByTestId('layout-palette-item').count(), 0)
    await page.keyboard.press('Escape')
    // Copy the full overset story through the same palette a viewer can open from Help.
    await page.mouse.click(...await point(100, 310))
    await page.keyboard.press('ControlOrMeta+Shift+p')
    await kit.getByTestId('layout-palette-field').fill('Copy')
    await kit.getByTestId('layout-palette-item').click()
    if (which === 'chromium') await page.waitForFunction(async () => (await navigator.clipboard.readText()) === 'A long programme note that does not fit its small frame. '.repeat(20))
    await app.focus()
    await page.keyboard.press('ControlOrMeta+j')
    await kit.getByTestId('layout-dialog').waitFor()
    await page.keyboard.press('Escape')
    await app.focus()
    await page.keyboard.press('ControlOrMeta+f')
    const field = kit.locator('.kui-find-host input').first()
    await field.fill('Spring concert')
    await page.waitForFunction(async () => {
      const text = (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection.text
      return text && text.anchor !== text.focus
    })
    await field.press('Escape')
    await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection.text == null)
  },

  async panels({ page, kit, app, view }) {
    await kit.getByTestId('layout-spread-0').click()
    const first = await view()
    await kit.getByTestId('layout-spread-1').click()
    await kit.locator('[data-testid="layout-workspace"][data-view]:not([data-view="' + first + '"])').waitFor()
    await kit.getByTestId('layout-size-original').click()
    await kit.locator('[data-testid="layout-workspace"][data-view="' + first + '"]').waitFor()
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

async function links({ page, kit, inspect }) {
  const graphic = (await inspect()).spreads[0].items.find((item) => item.asset != null)
  await kit.getByTestId('layout-link-go-' + graphic.asset).click()
  await page.waitForFunction(async (id) => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection.items[0] === id, graphic.id)
  assert.equal(await kit.locator('[data-testid^="layout-link-relink-"], [data-testid^="layout-link-update-"], [data-testid^="layout-link-embed-"], [data-testid^="layout-link-unembed-"]').count(), 0)
}

async function checkViewer(fixture, check) {
  const e = await open(fixture)
  const version = () => e.page.evaluate(async () => ({
    file: window.devHost.files.get('Sample.klayout').version,
    kdmState: Array.from(new Uint8Array(await window.devHost.connection().kdmState.version())),
  }))
  const before = await version()
  await check(e)
  assert.deepEqual(await version(), before)
  assert.equal(await e.page.evaluate(() => window.devHost.changes.some((change) => change.dirty)), false)
  assert.deepEqual(await e.app.evaluate(() => window.viewerEvents), [])
  await e.page.close()
}

try {
  assert.ok(!only || Object.hasOwn(cases, only), 'unknown viewer case')
  for (const [name, check] of Object.entries(cases)) {
    if (only && only !== name) continue
    await checkViewer(name === 'panels' ? null : 'check-overset', check)
    if (name === 'panels') await checkViewer('check-low-resolution', links)
    console.log(which, name, 'passed')
  }
} finally {
  await browser.close()
  await server.close()
}
