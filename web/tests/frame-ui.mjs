// The editor's frame, menus, tool rail and canvas as the frame redesign asks (L-UI1..8), through the
// development host in Chinese, 1280 px wide: the top bar's save state, Ask Agent and More; a tool
// rail whose tools (and the tools in its flyouts) each have their own icon and say their name and
// key; an icon on every menu row and different icons on a menu's submenus; File's own New Layout…;
// a page with a soft shadow on every side and quiet margin guides that View still hides; an edit
// that saves itself.
// node tests/frame-ui.mjs [chromium|webkit]
import './platform.mjs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } })
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const kit = page.frameLocator('#kit')
const MENUS = ['File', 'Edit', 'Layout', 'Type', 'Object', 'Table', 'View', 'Help']
/** The drawn icon of a button or menu row: its first svg's markup. */
const iconOf = (locator) => locator.evaluate((element) => element.querySelector('svg')?.innerHTML ?? '')
const closeMenus = async () => {
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await page.waitForTimeout(150)
}

/** The pixels of the window in an RGBA array, read back in the page: [width, data]. */
async function pixels() {
  const png = (await page.screenshot()).toString('base64')
  return page.evaluate(async (data) => {
    const image = new Image()
    image.src = `data:image/png;base64,${data}`
    await image.decode()
    const canvas = document.createElement('canvas')
    canvas.width = image.width
    canvas.height = image.height
    const context = canvas.getContext('2d')
    context.drawImage(image, 0, 0)
    return { width: image.width, data: Array.from(context.getImageData(0, 0, image.width, image.height).data) }
  }, png)
}
const at = (shot, x, y) => {
  const i = (Math.round(y) * shot.width + Math.round(x)) * 4
  return shot.data.slice(i, i + 3)
}
const light = ([r, g, b]) => (r + g + b) / 3
const saturation = ([r, g, b]) => Math.max(r, g, b) - Math.min(r, g, b)

try {
  await page.goto(`${origin}/dev.html?locale=zh-CN`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await kit.locator('[data-testid="layout-workspace"][data-view]').waitFor()
  await page.waitForTimeout(800)

  // L-UI3: the top bar's right side is the save state, Ask Agent and More, and no Export button.
  step('the top bar says Saved', (await kit.getByTestId('layout-save-state').getAttribute('data-state')) === 'saved')
  step('the top bar has Ask Agent and More', (await kit.getByTestId('layout-ask-agent').count()) === 1 && (await kit.getByTestId('layout-more').count()) === 1)
  step('no Export button in the top bar', (await kit.getByTestId('layout-export').count()) === 0)

  // L-UI1: every tool on the rail and in its flyouts has an icon of its own, and names itself and its key.
  const tools = new Map()
  for (const button of await kit.locator('[data-testid="layout-tool-rail"] .kui-tool-slot > button').all()) {
    tools.set(await button.getAttribute('data-testid'), { icon: await iconOf(button), label: await button.getAttribute('aria-label') })
  }
  for (const slot of await kit.locator('[data-testid="layout-tool-rail"] .kui-tool-slot[data-grouped="true"]').all()) {
    await slot.click({ button: 'right' })
    const flyout = kit.locator('.kui-tool-flyout')
    await flyout.waitFor()
    for (const item of await flyout.locator('[role="menuitemradio"]').all()) tools.set(await item.getAttribute('data-testid'), { icon: await iconOf(item), label: (await item.innerText()).replace(/\s+/g, ' ') })
    await closeMenus()
  }
  const byIcon = new Map()
  for (const [id, { icon }] of tools) byIcon.set(icon, [...(byIcon.get(icon) ?? []), id])
  const shared = [...byIcon.values()].filter((ids) => ids.length > 1)
  step('every tool has its own icon', tools.size >= 25 && shared.length === 0, `${tools.size} tools; shared: ${JSON.stringify(shared)}`)
  step('the two selection tools differ', tools.get('layout-tool-selection')?.icon !== tools.get('layout-tool-directSelection')?.icon)
  step('the pen and the pencil differ', Boolean(tools.get('layout-tool-pencil')) && tools.get('layout-tool-pen')?.icon !== tools.get('layout-tool-pencil')?.icon)
  step('a tool names itself and its key', tools.get('layout-tool-selection')?.label === '选择工具 (V)' && tools.get('layout-tool-directSelection')?.label === '直接选择工具 (A)', JSON.stringify([tools.get('layout-tool-selection')?.label, tools.get('layout-tool-directSelection')?.label]))

  // L-UI4: every row of every menu has an icon; a menu's submenus have different icons.
  const bare = []
  const sameSubmenus = []
  for (const menu of MENUS) {
    await kit.getByTestId(`layout-menu-${menu}`).click()
    const rows = kit.locator('[role="menu"]').last().locator('[role="menuitem"], [role="menuitemradio"]')
    await rows.first().waitFor()
    const seen = new Map()
    for (const row of await rows.all()) {
      if (!(await row.isVisible())) continue
      const name = (await row.innerText()).split('\n')[0].trim()
      const icon = await iconOf(row)
      if (!icon) bare.push(`${menu}: ${name}`)
      if ((await row.getAttribute('aria-haspopup')) === 'menu') {
        if (seen.has(icon)) sameSubmenus.push(`${menu}: ${seen.get(icon)} = ${name}`)
        seen.set(icon, name)
      }
    }
    await closeMenus()
  }
  step('every menu row has an icon', bare.length === 0, bare.join(', '))
  step('the submenus of a menu have different icons', sameSubmenus.length === 0, sameSubmenus.join(', '))

  // L-UI5: File's own row that makes a new layout says so (the host's New stands beside it).
  await kit.getByTestId('layout-menu-File').click()
  step('File › New Layout…', (await kit.getByTestId('layout-control-file.new').innerText()).includes('新建版面…'))
  await closeMenus()

  // L-UI7: the page casts a soft shadow on every side; the margin guides are a quiet grey that View hides.
  const surface = await kit.getByTestId('kit-canvas-surface').boundingBox()
  const [zoom, left, top] = (await kit.getByTestId('layout-workspace').getAttribute('data-view')).split(' ').map(Number)
  const spread = (await page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details)).canvas.spreads[0]
  const screen = (x, y) => [surface.x + (spread.x + x - left) * zoom, surface.y + (spread.y + y - top) * zoom]
  const [x0, y0] = screen(0, 0)
  const [x1, y1] = screen(612, 792)
  const middle = (y0 + y1) / 2
  const shot = await pixels()
  const board = at(shot, x0 - 40, middle)
  const sides = { left: at(shot, x0 - 2, middle), right: at(shot, x1 + 1, middle), top: at(shot, (x0 + x1) / 2, y0 - 2), bottom: at(shot, (x0 + x1) / 2, y1 + 2) }
  const shaded = Object.values(sides).every((pixel) => light(pixel) < light(board) - 2 && light(pixel) > light(board) - 40)
  step('the page casts a soft shadow on every side', shaded, JSON.stringify({ board, ...sides }))
  step('no hard grey edge on the right', light(at(shot, x1 + 2, middle)) > 200 && Math.abs(light(sides.left) - light(sides.right)) < 20, JSON.stringify([sides.left, at(shot, x1 + 2, middle)]))
  /** The darkest pixel between the page's left edge and its left margin and a little past it: the margin guide. */
  const marginIn = (picture) => {
    let darkest = null
    for (let x = Math.ceil(x0 + 3); x < x0 + 36 * zoom + 3; x += 1) {
      const pixel = at(picture, x, middle)
      if (!darkest || light(pixel) < light(darkest)) darkest = pixel
    }
    return darkest
  }
  const margin = marginIn(shot)
  step('the margin guide shows, quiet and grey', light(margin) < 245 && saturation(margin) < 40, JSON.stringify(margin))
  await kit.getByTestId('layout-menu-View').click()
  await kit.locator('[data-kit-ui-id="menu:View/Grids & Guides"]').hover()
  await kit.getByTestId('layout-control-view.margins').click()
  await page.waitForTimeout(600)
  const hidden = marginIn(await pixels())
  step('View › Margins and Columns hides it', light(hidden) > 250, JSON.stringify(hidden))
  await kit.getByTestId('layout-menu-View').click()
  await kit.locator('[data-kit-ui-id="menu:View/Grids & Guides"]').hover()
  await kit.getByTestId('layout-control-view.margins').click()
  await closeMenus()

  // L-UI3: an edit saves itself; the top bar says Saved again and offers no Save button.
  const version = () => page.evaluate(() => window.devHost.files.get('Sample.klayout')?.version ?? 0)
  const before = await version()
  await kit.getByTestId('ribbon-tab-home').click()
  await kit.getByTestId('layout-cmd-layout.pages.insert').click()
  step('Insert Page saves without Save', await until(async () => (await version()) > before, 80), `version ${before} → ${await version()}`)
  step('and the top bar says Saved', await until(async () => (await kit.getByTestId('layout-save-state').getAttribute('data-state')) === 'saved', 40))
  step('no Save button left', (await kit.getByTestId('layout-save').count()) === 0)
  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
