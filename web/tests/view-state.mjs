// The person's view of a layout (Y9), through the development host: node tests/view-state.mjs
// [chromium|webkit]. The page in the middle of the view and the camera are kept by the host once the
// view rests, never in the file; opened again, the view comes back. Needs the engine built into
// public/ (pnpm engine).
import './platform.mjs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(15000)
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
const viewOf = async () => (await kit.getByTestId('layout-workspace').getAttribute('data-view'))?.split(' ').map(Number) ?? []
const kept = () =>
  page.evaluate(() => {
    const path = [...window.devHost.files.keys()].find((name) => name.endsWith('.klayout'))
    return window.devHost.history.viewState(path)?.state ?? null
  })
const near = (a, b, by = 1) => Math.abs(a - b) <= by
try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=en-US&view-state=1`)
  await ready()
  step('the canvas has a view', await until(async () => (await viewOf()).length === 3))
  const fileBefore = await page.evaluate(() => [...window.devHost.files.values()][0]?.version)
  // Zoom in with the keyboard on the canvas and wait for the view to rest.
  await kit.getByTestId('kit-canvas-surface').click({ position: { x: 20, y: 20 } })
  const mod = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
  await page.keyboard.press(`${mod}+Equal`)
  await page.keyboard.press(`${mod}+Equal`)
  const [zoom, x, y] = await viewOf()
  step('the host keeps the page and the camera once the view rests', await until(async () => {
    const state = await kept()
    return state?.v === 1 && typeof state.page === 'string' && near(state.camera?.zoom, zoom, 1e-6) && near(state.camera?.x, x) && near(state.camera?.y, y)
  }, 60), JSON.stringify(await kept()))
  step('the file is not changed by the view', (await page.evaluate(() => [...window.devHost.files.values()][0]?.version)) === fileBefore)
  await page.evaluate(() => window.devHost.reload())
  await ready()
  step('opened again with the camera they left', await until(async () => {
    const [z2, x2, y2] = await viewOf()
    return near(z2, zoom, 1e-6) && near(x2, x) && near(y2, y)
  }, 100), JSON.stringify({ now: await viewOf(), was: [zoom, x, y] }))
  // On a busy machine the canvas can draw before it learns its size: the view is restored after the
  // canvas is placed, not before, where fitting the first spread would overwrite it.
  await page.addInitScript(() => {
    const Real = window.ResizeObserver
    window.ResizeObserver = class extends Real {
      constructor(callback) {
        let waiting = true
        super((entries, observer) => {
          if (!waiting || !entries.some((entry) => entry.target.tagName === 'CANVAS')) return callback(entries, observer)
          setTimeout(() => {
            waiting = false
            callback(entries, observer)
            window.sizedLate = true
          }, 600)
        })
      }
    }
  })
  await page.evaluate(() => window.devHost.reload())
  await ready()
  step('the canvas learned its size late', await until(() => kit.locator('body').evaluate(() => window.sizedLate === true)))
  await page.waitForTimeout(1500)
  step('opened again so, with the camera they left', await until(async () => {
    const [z3, x3, y3] = await viewOf()
    return near(z3, zoom, 1e-6) && near(x3, x) && near(y3, y)
  }, 30), JSON.stringify({ now: await viewOf(), was: [zoom, x, y] }))
  step('and the host still keeps it', near((await kept())?.camera?.zoom ?? 0, zoom, 1e-6), JSON.stringify(await kept()))
} finally {
  await browser.close()
  await server.close()
}
if (failures) process.exit(1)
console.log(`${which}: view state passed`)
