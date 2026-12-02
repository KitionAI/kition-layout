import './platform.mjs'
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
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
      window.workerCall = request => new Promise((resolve, reject) => {
        const token = id--
        function answer({data}) {
          if (data.id !== token) return
          worker.removeEventListener('message',answer)
          if (data.ok) resolve(data.value)
          else reject(new Error(data.error))
        }
        worker.addEventListener('message',answer)
        send.call(worker,{id:token,request})
      })
    }
    return send.call(this,packet,...rest)
  }
  window.messages = []
  const post = MessagePort.prototype.postMessage
  MessagePort.prototype.postMessage = function (msg, ...args) {
    if (['host/leaseAcquire','host/leaseRelease','host/notify','replica/changed'].includes(msg?.method)) window.messages.push(msg)
    return post.call(this, msg, ...args)
  }
})
const ready = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, {timeout: 90000})
const kit = page.frameLocator('#kit')
const frame = async () => (await page.$('#kit')).contentFrame()
const run = (command, params = {}) => page.evaluate(async step => (await window.devHost.connection().ai.run([step], false)).completed[0]?.result, {command, params})
const inspect = () => page.evaluate(async () => (await window.devHost.connection().ai.inspect()).details)
const peer = {principal:'ada', name:'Ada', color:'#bd4776'}
const peers = (presence, scope) => page.evaluate(({presence,scope,peer}) => window.devHost.setPeers(presence ? [{...peer,selection:[],...presence}] : [], scope ? [{scope,holder:{principalId:'ada',name:'Ada',color:peer.color,self:false}}] : []), {presence,scope,peer})
async function picture(scheme, kind) {
  const mark = kit.locator('[data-mark="' + kind + '"]').first()
  const target = kind === 'caret' ? mark.locator('.kui-collaborator-flag') : mark
  await target.waitFor()
  if (kind === 'caret') assert.equal(await target.textContent(), 'Ada')
  const png = await target.screenshot({path:'test-results/live-editing/' + which + '-' + scheme + '-' + kind + '.png'})
  const pixels = await page.evaluate(async png => {
    const image = new Image()
    image.src = 'data:image/png;base64,' + png
    await image.decode()
    const canvas = document.createElement('canvas')
    canvas.width = image.width
    canvas.height = image.height
    const ctx = canvas.getContext('2d')
    ctx.drawImage(image,0,0)
    const bytes = ctx.getImageData(0,0,image.width,image.height).data
    let count = 0
    for (let i=0; i<bytes.length; i+=4) if (bytes[i]===189 && bytes[i+1]===71 && bytes[i+2]===118) count++
    return count
  },png.toString('base64'))
  assert(pixels >= 4, scheme + ' ' + kind + ' paints Ada’s colour')
}
try {
  await page.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?locale=en-US&live=1&leases=1&replica=1&presence=1')
  await ready()
  assert(await page.evaluate(() => !!window.devHost.connection().live), 'runtime negotiates live editing')
  const d = await inspect()
  const spread = d.spreads[0], left = spread.pages[0].bounds[0]
  const made = await run('frame.add',{rect:[left+75,120,left+275,200],content:'text',text:'Shared story',caret:false})
  const other = await run('frame.add',{rect:[left+300,280,left+400,370],content:'unassigned'})
  const f = await frame()
  await f.evaluate(() => { window.messages.length = 0 })
  await run('object.opacity',{ids:[made.id],opacity:0.8})
  const scope = await f.evaluate(() => window.messages.filter(m => m.method === 'host/leaseAcquire').map(m => m.params.scope).find(s => JSON.parse(s).type === 'object'))
  assert(scope, 'restyling leases the frame by durable ID')
  const id = JSON.parse(scope).id
  const point = async () => {
    const box = await kit.getByTestId('kit-canvas-surface').boundingBox()
    const [z,x,y] = (await kit.getByTestId('layout-workspace').getAttribute('data-view')).split(' ').map(Number)
    const at = d.canvas.spreads[0]
    return {x:box.x+(at.x+95-x)*z,y:box.y+(at.y+132-y)*z}
  }
  const p = await point()
  await page.mouse.click(p.x,p.y)
  await page.waitForFunction(id => window.devHost.presences.at(-1)?.selection.includes(id), id)
  await kit.locator('[data-kit-ui-id="tool:type"]').first().click()
  await page.mouse.click(p.x,p.y)
  await page.waitForFunction(() => !!window.devHost.presences.at(-1)?.caret)
  const caret = await page.evaluate(() => window.devHost.presences.at(-1).caret)
  const outputs = async () => {
    const print = await f.evaluate(() => window.workerCall({method:'execute',command:'file.print',params:{}}))
    const pdf = JSON.parse(print.result)
    const html = await run('file.export',{format:'html'})
    const thumbnail = await kit.locator('canvas.layout-thumb[data-drawn]').first().evaluate(el => el.toDataURL())
    assert(pdf?.data && html?.data && thumbnail.length)
    return [pdf.data,html.data,thumbnail]
  }
  const clean = await outputs()
  for (const theme of ['light','dark']) {
    await page.evaluate(theme => window.devHost.setScheme(theme),theme)
    for (const kind of ['selection','caret','lease']) {
      await peers(kind === 'selection' ? {selection:[id]} : kind === 'caret' ? {caret} : {},kind === 'lease' ? scope : null)
      await picture(theme,kind)
    }
  }
  assert.deepEqual(await outputs(),clean)
  const before = await run('file.history')
  for (const command of ['object.opacity','arrange.bringToFront','edit.delete']) {
    await f.evaluate(() => { window.messages.length = 0 })
    await run(command,command === 'object.opacity' ? {ids:[other.id,made.id],opacity:0.4} : {ids:[made.id]})
    assert(await f.evaluate(() => window.messages.some(m => m.method === 'host/notify' && m.params.title.includes('Ada') && m.params.color === '#bd4776')),command)
  }
  assert.deepEqual(await run('file.history'),before)
  await peers(null,null)
  // A second Wasm document submits changes through the editor's negotiated live endpoint.
  await page.evaluate(async () => {
    const conn = window.devHost.connection(), batch = await conn.live.export()
    await conn.live.accept(1,batch.changes)
    await conn.save()
    const full = window.devHost.history.replica('Sample.klayout')
    const mod = await import('/engine/kition_layout_kit.js')
    await mod.default()
    const writer = mod.LayoutDocument.openWithReplica('Sample.klayout',new Uint8Array(),new Uint8Array(full.snapshot),new Uint8Array(full.blobs))
    writer.startLive(1n)
    let seq = 1
    window.remote = async (command,params) => {
      writer.execute(command,JSON.stringify(params))
      const changes = writer.exportLive()
      await conn.live.receive(++seq,changes.buffer,writer.blobs().buffer)
      writer.acceptLive(BigInt(seq),changes)
    }
  })
  const remote = (command,params) => page.evaluate(([c,p]) => window.remote(c,p),[command,params])
  const sink = kit.locator('textarea.kui-text-sink')
  await sink.focus()
  await sink.evaluate(el => {
    el.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))
    el.dispatchEvent(new CompositionEvent('compositionupdate',{data:'ni',bubbles:true}))
  })
  const selection = (await inspect()).selection.text
  const viewport = await kit.getByTestId('layout-workspace').getAttribute('data-view')
  await remote('object.opacity',{ids:[other.id],opacity:0.45})
  assert.deepEqual((await inspect()).selection.text,selection)
  assert.equal(await kit.getByTestId('layout-workspace').getAttribute('data-view'),viewport)
  assert(await sink.evaluate(el => el === document.activeElement))
  await sink.evaluate(el => el.dispatchEvent(new CompositionEvent('compositionend',{data:'',bubbles:true})))
  await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
  await page.mouse.move(p.x,p.y)
  await page.mouse.down()
  await page.mouse.move(p.x+12,p.y+8,{steps:4})
  await remote('object.opacity',{ids:[other.id],opacity:0.5})
  await page.mouse.move(p.x+40,p.y+14,{steps:4})
  await page.mouse.up()
  assert((await inspect()).spreads[0].items.find(i=>i.id===made.id).bounds[0] > left+85,'drag commits after receiving')
  await remote('edit.delete',{ids:[made.id]})
  assert(!(await inspect()).selection.items.includes(made.id))
  await page.evaluate(() => window.devHost.connection().save())
  const changed = await f.evaluate(() => window.messages.some(m => m.method === 'replica/changed'))
  assert(changed,'control sends edit notifications')
  await page.evaluate(() => window.devHost.reload())
  await ready()
  assert.equal(await (await frame()).evaluate(() => window.messages.filter(m => m.method === 'replica/changed').length),0)
  console.log(which + ': live editing passed')
} finally {
  await browser.close()
  await server.close()
}
