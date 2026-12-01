// The editor in each display mode, through the development host: node tests/modes.mjs [chromium|webkit]
import './platform.mjs'
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { runModeSmoke } from '@kition/sdk/dev-host/mode-smoke'

const browserType = process.argv[2] === 'webkit' ? webkit : chromium
const config = new URL('../vite.config.ts', import.meta.url).pathname

await runModeSmoke({
  kit: 'kit.layout',
  config,
  browser: browserType,
  createServer,
})

// Export… is the frame's (its top-bar button, File › Export…); the shared editor test checks it.
const homeCommands = ['layout-home-place', 'layout-cmd-layout.pages.insert', 'layout-cmd-layout.parents.new', 'layout-home-document-setup', 'layout-home-paragraph-style', 'layout-home-templates']
const server = await createServer({ configFile: config, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await browserType.launch()
try {
  for (const width of [1440, 1024]) {
    const page = await browser.newPage({ viewport: { width, height: 900 } })
    const errors = []
    page.on('pageerror', (error) => errors.push(error.message))
    await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=en-US`)
    await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '))
    const kit = page.frameLocator('#kit')
    await kit.getByTestId('layout-tool-selection').waitFor()
    assert.equal(await kit.locator('.kui-app').getAttribute('data-mode'), 'menus')
    await kit.getByTestId('ribbon-tab-home').click()
    const home = kit.getByTestId('ribbon-drop-home')
    for (const id of homeCommands) await home.getByTestId(id).hover({ trial: true })
    assert.equal(await home.locator('[data-testid^="layout-home-tool-"]').count(), 0, 'Home leaves drawing tools on the rail')
    assert.deepEqual(errors, [])
    await page.close()
  }
} finally {
  await browser.close()
  await server.close()
}
