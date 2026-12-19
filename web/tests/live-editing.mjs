import './platform.mjs'
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
/** An inspected page's or object's area as a box [x0, y0, x1, y1]. */
const boxOf = (area) => [area.x, area.y, area.x + area.width, area.y + area.height]


const which = process.argv[2] ?? 'chromium'
const server = await createServer({
  configFile: new URL('../vite.config.ts', import.meta.url).pathname,
  server: { port: 0, host: '127.0.0.1' },
  logLevel: 'error',
})
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(15000)
await page.addInitScript(() => {
  // Read print output directly from the open editor worker (printing is a person-only command).
  const send = Worker.prototype.postMessage
  Worker.prototype.postMessage = function (packet, ...rest) {
    if (packet.request?.method === 'open') {
      const worker = this
      let id = -1
      window.workerCall = (request) =>
        new Promise((resolve, reject) => {
          const token = id--
          function answer({ data }) {
            if (data.id !== token) return
            worker.removeEventListener('message', answer)
            if (data.ok) resolve(data.value)
            else reject(new Error(data.error))
          }
          worker.addEventListener('message', answer)
          send.call(worker, { id: token, request })
        })
    }
    return send.call(this, packet, ...rest)
  }
  window.changedCount = 0
  window.messages = []
  const post = MessagePort.prototype.postMessage
  MessagePort.prototype.postMessage = function (msg, ...args) {
    if (msg?.method === 'kdmState/changed') window.changedCount++
    if (['host/leaseAcquire', 'host/leaseRelease', 'host/notify', 'kdmState/changed'].includes(msg?.method)) window.messages.push(msg)
    return post.call(this, msg, ...args)
  }
})
const ready = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
const kit = page.frameLocator('#kit')
const frame = async () => (await page.$('#kit')).contentFrame()
const run = (command, params = {}) =>
  page.evaluate(async (step) => (await window.devHost.connection().ai.run([step], false, { origin: 'system' })).completed[0]?.result, { command, params })
const inspect = () => page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details)
const peer = { principal: 'ada', name: 'Ada', color: '#bd4776' }
const peers = (presence, scope) =>
  page.evaluate(
    ({ presence, scope, peer }) =>
      window.devHost.setPeers(
        presence ? [{ ...peer, selection: [], ...presence }] : [],
        scope ? [{ scope, holder: { principalId: 'ada', name: 'Ada', color: peer.color, self: false } }] : [],
      ),
    { presence, scope, peer },
  )
async function picture(scheme, kind) {
  const mark = kit.locator('[data-mark="' + kind + '"]').first()
  const target = kind === 'caret' ? mark.locator('.kui-collaborator-flag') : mark
  await target.waitFor()
  if (kind === 'caret') assert.equal(await target.textContent(), 'Ada')
  const png = await target.screenshot({ path: 'test-results/live-editing/' + which + '-' + scheme + '-' + kind + '.png' })
  const pixels = await page.evaluate(async (png) => {
    const image = new Image()
    image.src = 'data:image/png;base64,' + png
    await image.decode()
    const canvas = document.createElement('canvas')
    canvas.width = image.width
    canvas.height = image.height
    const ctx = canvas.getContext('2d')
    ctx.drawImage(image, 0, 0)
    const bytes = ctx.getImageData(0, 0, image.width, image.height).data
    let count = 0
    for (let i = 0; i < bytes.length; i += 4) if (bytes[i] === 189 && bytes[i + 1] === 71 && bytes[i + 2] === 118) count++
    return count
  }, png.toString('base64'))
  assert(pixels >= 4, scheme + ' ' + kind + ' paints Ada’s colour')
}
try {
  await page.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?locale=en-US&live=1&leases=1&kdm-state=1&presence=1')
  await ready()
  assert(await page.evaluate(() => !!window.devHost.connection().live), 'runtime negotiates live editing')
  const d = await inspect()
  const spread = d.spreads[0],
    left = boxOf(spread.pages[0].area)[0]
  const made = await run('frame.add', { frame: { x: left + 75, y: 120, width: 200, height: 80 }, content: 'text', text: 'Shared story', caret: false })
  const toDelete = await run('frame.add', { frame: { x: left + 75, y: 210, width: 200, height: 50 }, content: 'text', text: 'Active frame', caret: false })
  const other = await run('frame.add', { frame: { x: left + 300, y: 280, width: 100, height: 90 }, content: 'unassigned' })
  const f = await frame()
  await f.evaluate(() => {
    window.messages.length = 0
  })
  await run('object.opacity', { ids: [made.id], opacity: 0.8 })
  const scope = await f.evaluate(() =>
    window.messages
      .filter((m) => m.method === 'host/leaseAcquire')
      .map((m) => m.params.scope)
      .find((s) => JSON.parse(s).type === 'object'),
  )
  assert(scope, 'restyling leases the frame by durable ID')
  const id = JSON.parse(scope).id
  const point = async () => {
    const box = await kit.getByTestId('kit-canvas-surface').boundingBox()
    const [z, x, y] = (await kit.getByTestId('layout-workspace').getAttribute('data-view')).split(' ').map(Number)
    const at = d.canvas.spreads[0]
    return { x: box.x + (at.x + 95 - x) * z, y: box.y + (at.y + 132 - y) * z }
  }
  const p = await point()
  await page.mouse.click(p.x, p.y)
  await page.waitForFunction((id) => window.devHost.presences.at(-1)?.selection.includes(id), id)
  await kit.locator('[data-kit-ui-id="tool:type"]').first().click()
  await page.mouse.click(p.x, p.y)
  await page.waitForFunction(() => !!window.devHost.presences.at(-1)?.caret)
  const caret = await page.evaluate(() => window.devHost.presences.at(-1).caret)
  const outputs = async () => {
    const print = await f.evaluate(() => window.workerCall({ method: 'execute', command: 'file.print', params: {} }))
    const pdf = JSON.parse(print.result)
    const html = await run('file.export', { format: 'html' })
    const png = await run('file.export', { format: 'png', pages: [1], dpi: 36 })
    const thumbnail = await kit
      .locator('canvas.layout-thumb[data-drawn]')
      .first()
      .evaluate((el) => el.toDataURL())
    assert(pdf?.data && html?.data && png?.data && thumbnail.length)
    return [pdf.data, html.data, png.data, thumbnail]
  }
  const clean = await outputs()
  for (const theme of ['light', 'dark']) {
    await page.evaluate((theme) => window.devHost.setScheme(theme), theme)
    for (const kind of ['selection', 'caret', 'lease']) {
      await peers(kind === 'selection' ? { selection: [id] } : kind === 'caret' ? { caret } : {}, kind === 'lease' ? scope : null)
      await picture(theme, kind)
    }
  }
  assert.deepEqual(await outputs(), clean)
  const before = await run('file.history')
  const heldVersion = await page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version())))
  const layer = (await inspect()).spreads[0].items.find((i) => i.id === made.id).layer
  const refuses = async (command, params) => {
    await f.evaluate(() => {
      window.messages.length = 0
    })
    await assert.rejects(run(command, params), /Ada is editing/)
    assert(
      await f.evaluate(() =>
        window.messages.some((m) => m.method === 'host/notify' && m.params.title.includes('Ada') && m.params.color === '#bd4776'),
      ),
      command,
    )
  }
  await refuses('object.opacity', { ids: [other.id, made.id], opacity: 0.4 })
  assert(await run('transform.info', { ids: [made.id] }), 'a held frame can still be inspected')
  await refuses('arrange.bringToFront', { ids: [made.id] })
  await refuses('edit.delete', { ids: [made.id] })
  await refuses('script.run', {
    text: JSON.stringify([
      { command: 'object.opacity', params: { ids: [other.id], opacity: 0.1 } },
      { command: 'object.opacity', params: { ids: [made.id], opacity: 0.2 } },
    ]),
  })
  await refuses('layer.set', { id: layer, name: 'blocked' })
  await refuses('layout.pages.move', { from: 0, to: 1 })
  assert.deepEqual(await run('file.history'), before)
  assert.deepEqual(await page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version()))), heldVersion)
  await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
  await f.evaluate(() => {
    window.messages.length = 0
  })
  await page.mouse.move(p.x, p.y)
  await page.mouse.down()
  await page.mouse.move(p.x + 30, p.y + 10, { steps: 3 })
  await page.mouse.up()
  await f.waitForFunction(() =>
    window.messages.some((m) => m.method === 'host/notify' && m.params.title.includes('Ada') && m.params.color === '#bd4776'),
  )
  assert.deepEqual(await page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version()))), heldVersion)
  await peers(null, null)
  await kit.locator('[data-kit-ui-id="tool:type"]').first().click()
  await page.mouse.click(p.x, p.y)
  // A second Wasm document submits changes through the editor's negotiated live endpoint.
  await page.evaluate(async () => {
    const conn = window.devHost.connection(),
      batch = await conn.live.export()
    await conn.live.accept(1, batch.changes)
    await conn.save()
    const full = window.devHost.history.kdmState('Sample.klayout')
    const mod = await import('/engine/kition_layout_kit.js')
    await mod.default()
    const writer = mod.LayoutDocument.openWithKdmState('Sample.klayout', new Uint8Array(), new Uint8Array(full.snapshot), new Uint8Array(full.blobs))
    writer.startLive(1n)
    let seq = 1
    window.remote = async (command, params) => {
      writer.execute(command, JSON.stringify(params))
      const changes = writer.exportLive()
      await conn.live.receive(++seq, changes.buffer, writer.blobs().buffer)
      writer.acceptLive(BigInt(seq), changes)
    }
  })
  const remote = (command, params) => page.evaluate(([c, p]) => window.remote(c, p), [command, params])
  const sink = kit.locator('textarea.kui-text-sink')
  await sink.focus()
  await sink.evaluate((el) => {
    el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
    el.dispatchEvent(new CompositionEvent('compositionupdate', { data: 'ni', bubbles: true }))
  })
  await f.waitForFunction(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationScene', args: [] })).composing)
  const currentSelection = () => f.evaluate(async () => (await window.workerCall({ method: 'info' })).inspected.selection.text)
  const selection = await currentSelection()
  const viewport = await kit.getByTestId('layout-workspace').getAttribute('data-view')
  await remote('object.opacity', { ids: [other.id], opacity: 0.45 })
  assert.deepEqual(await currentSelection(), selection)
  assert(await f.evaluate(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationScene', args: [] })).composing))
  assert.equal(await kit.getByTestId('layout-workspace').getAttribute('data-view'), viewport)
  assert(await sink.evaluate((el) => el === document.activeElement))
  await sink.evaluate((el) => el.dispatchEvent(new CompositionEvent('compositionend', { data: '', bubbles: true })))
  await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
  await page.mouse.move(p.x, p.y)
  await page.mouse.down()
  await page.mouse.move(p.x + 12, p.y + 8, { steps: 4 })
  await remote('object.opacity', { ids: [other.id], opacity: 0.5 })
  await page.mouse.move(p.x + 40, p.y + 14, { steps: 4 })
  await page.mouse.up()
  assert(boxOf((await inspect()).spreads[0].items.find((i) => i.id === made.id).area)[0] > left + 85, 'drag commits after receiving')
  await remote('edit.delete', { ids: [made.id] })
  assert(!(await inspect()).selection.items.includes(made.id))
  await kit.locator('[data-kit-ui-id="tool:type"]').first().click()
  const zoom = Number((await kit.getByTestId('layout-workspace').getAttribute('data-view')).split(' ')[0])
  await page.mouse.click(p.x, p.y + 90 * zoom)
  await f.waitForFunction(async (story) => (await window.workerCall({ method: 'info' })).inspected.selection.text?.story === story, toDelete.story)
  await sink.focus()
  await sink.evaluate((el) => {
    el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
    el.dispatchEvent(new CompositionEvent('compositionupdate', { data: 'temp', bubbles: true }))
  })
  await f.waitForFunction(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationScene', args: [] })).composing)
  await remote('edit.delete', { ids: [toDelete.id] })
  assert.equal((await inspect()).selection.text ?? null, null)
  assert.equal(
    await f.evaluate(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationScene', args: [] })).composing),
    false,
  )
  await f.waitForFunction(() => window.messages.some((m) => m.method === 'host/notify' && m.params.title.includes('removed')))
  const kid = await run('frame.add', { frame: { x: left + 60, y: 400, width: 30, height: 30 }, content: 'unassigned' })
  const sibling = await run('frame.add', { frame: { x: left + 100, y: 400, width: 30, height: 30 }, content: 'unassigned' })
  const group = await run('arrange.group', { ids: [kid.id, sibling.id] })
  const rows = await f.evaluate(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationScene', args: [] })).rows)
  const groupId = rows.find((r) => r.kind === 'item' && r.local === group.id).id
  const child = rows.find((r) => r.kind === 'item' && r.local === kid.id)
  assert.equal(child.parent, groupId)
  await peers({}, JSON.stringify({ type: 'page', page: groupId }))
  await refuses('object.opacity', { ids: [kid.id], opacity: 0.2 })
  await peers({}, JSON.stringify({ type: 'object', page: groupId, id: child.id }))
  await refuses('arrange.ungroup', { ids: [group.id] })
  await peers(null, null)
  await run('swatch.add', { name: 'Rose', color: { rgb: '#FF3355' } })
  await run('style.paragraph.add', { name: 'Caption' })
  const defs = await f.evaluate(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationScene', args: [] })).rows)
  for (const [kind, name, command, params] of [
    ['swatch', 'Rose', 'swatch.set', { name: 'Rose', color: { rgb: '#112233' } }],
    ['paragraph', 'Caption', 'style.paragraph.edit', { name: 'Caption', to: 'Changed' }],
  ]) {
    const definition = defs.find((r) => r.kind === kind && r.name === name)
    await peers({}, JSON.stringify({ type: 'object', page: 'layout', id: definition.id }))
    await refuses(command, params)
  }
  await peers(null, null)
  // L2: a drag takes the frame's lease at the press and reconfirms it before the release writes.
  // Mid-drag this session's lease expires and Ada takes the frame: the drag is dropped, nothing is
  // written, and the person is told who holds it.
  const dragged = await run('frame.add', { frame: { x: left + 300, y: 450, width: 150, height: 70 }, content: 'text', text: 'Drag me', caret: false })
  await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
  const otherRow = (await f.evaluate(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationScene', args: [] })).rows)).find(
    (r) => r.kind === 'item' && r.local === dragged.id,
  )
  const otherScope = JSON.stringify({ type: 'object', page: otherRow.parent, id: otherRow.id })
  const box = await kit.getByTestId('kit-canvas-surface').boundingBox()
  const [vz, vx, vy] = (await kit.getByTestId('layout-workspace').getAttribute('data-view')).split(' ').map(Number)
  const at = d.canvas.spreads[0]
  const centre = { x: box.x + (at.x + 375 - vx) * vz, y: box.y + (at.y + 485 - vy) * vz }
  const otherBounds = async () => boxOf((await inspect()).spreads[0].items.find((i) => i.id === dragged.id).area)
  const placed = await otherBounds()
  const unchanged = await page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version())))
  await f.evaluate(() => {
    window.messages.length = 0
  })
  await page.mouse.move(centre.x, centre.y)
  await page.mouse.down()
  try {
    await page.mouse.move(centre.x + 30, centre.y + 10, { steps: 3 })
    await f.waitForFunction((scope) => window.messages.some((m) => m.method === 'host/leaseAcquire' && m.params.scope === scope), otherScope)
    await page.evaluate(
      ({ scope, peer }) => {
        const lease = { scope, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }
        window.devHost.setPeers([{ ...peer, selection: [] }], [lease])
        window.devHost.connection().leasesChanged([lease])
      },
      { scope: otherScope, peer },
    )
    // The editor has heard it: Ada's lease is drawn on the frame.
    await kit.locator('[data-mark="lease"]').first().waitFor()
  } finally {
    await page.mouse.up()
  }
  await f.waitForFunction(() =>
    window.messages.some((m) => m.method === 'host/notify' && m.params.title === 'Ada is editing this object' && m.params.color === '#bd4776'),
  )
  assert.deepEqual(await otherBounds(), placed, 'a drag whose lease was lost writes nothing')
  assert.deepEqual(await page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version()))), unchanged)
  await peers(null, null)
  // Still held at the release: the same drag moves the frame.
  await page.mouse.move(centre.x, centre.y)
  await page.mouse.down()
  await page.mouse.move(centre.x + 30, centre.y + 10, { steps: 3 })
  await page.mouse.up()
  await page.waitForFunction(
    async ([id, x]) => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.spreads[0].items.find((i) => i.id === id).area.x > x,
    [dragged.id, placed[0]],
  )
  await page.evaluate(() => window.devHost.connection().save())
  const changed = await f.evaluate(() => window.changedCount > 0)
  assert(changed, 'control sends edit notifications')
  await f.evaluate(() => {
    window.oldFrame = true
  })
  await page.evaluate(() => window.devHost.reload())
  await ready()
  await page.waitForFunction(() => document.querySelector('#kit')?.contentWindow?.oldFrame === undefined && !!window.devHost.connection()?.live)
  assert.equal(await page.evaluate(async () => (await window.devHost.connection().live.export()).changes.byteLength), 0)
  assert.equal(await (await frame()).evaluate(() => window.changedCount), 0)
  // Reopen this very checkpoint as a viewer on the development host's in-memory file store.
  await page.evaluate(async () => {
    window.history.replaceState(null, '', location.href + '&role=viewer')
    await window.devHost.reload()
  })
  await ready()
  await page.evaluate(async ({ author, id }) => window.devHost.connection().historyAuthors.show([{ author, objects: [id] }]), {
    author: peer,
    id: groupId,
  })
  await kit.locator('[data-mark="history"]').first().waitFor()
  await page.evaluate(() => window.devHost.connection().historyAuthors.clear())
  await kit.locator('[data-mark="history"]').first().waitFor({ state: 'detached' })
  console.log(which + ': live editing passed')
} finally {
  await browser.close()
  await server.close()
}
