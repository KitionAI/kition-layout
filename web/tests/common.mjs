// The shared editor test of KitCommon 1.0 on the sample layout, through the development host: the
// export button and dialog with every format of `exports`, the File menu's order, the command
// palette, find and the zoom control (a key a command of the kit holds passes as ceded, CM-T4).
// node tests/common.mjs [chromium|webkit]
import './platform.mjs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { runCommonSmoke } from '@kition/sdk/dev-host/common-smoke'
import manifest from '../../kit.json' with { type: 'json' }

await runCommonSmoke({
  kit: manifest.id,
  config: new URL('../vite.config.ts', import.meta.url).pathname,
  browser: process.argv[2] === 'webkit' ? webkit : chromium,
  createServer,
  expect: { exports: manifest.exports.length, find: true, zoom: true },
})
