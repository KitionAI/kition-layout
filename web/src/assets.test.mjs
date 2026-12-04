// Placed files in the host's asset store, without a browser: node --test src/assets.test.mjs
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { PlacedFilesUnavailable, feedEngine, keepHeld, keepPlaced, mimeOf } from './assets.ts'

const REF = 'kition-asset:' + 'a'.repeat(64)

function store(keeps = true) {
  const kept = new Map()
  return {
    kept,
    keeps: () => keeps,
    put: async (bytes, mime, name) => {
      if (!keeps) return null
      kept.set(REF, { bytes, mime, name })
      return REF
    },
    get: async (ref) => (kept.has(ref) ? { bytes: kept.get(ref).bytes.buffer, mime: kept.get(ref).mime } : null),
  }
}

function engine(held = [], wanted = []) {
  const given = []
  return {
    given,
    wanted: async () => wanted,
    give: async (ref, bytes) => {
      given.push([ref, bytes.byteLength])
      return true
    },
    held: async () => held,
    bytesOf: async () => new Uint8Array([1, 2, 3]),
  }
}

test('placing keeps the bytes in the host first; a host without the store refuses it', async () => {
  const host = store()
  await keepPlaced(host, 'file.place', { base64: btoa('png!'), name: 'dot.PNG' }, 'no store')
  assert.equal(host.kept.get(REF).mime, 'image/png')
  assert.equal(host.kept.get(REF).name, 'dot.PNG')
  await assert.rejects(keepPlaced(store(false), 'place.load', { base64: btoa('x') }, 'no store'), PlacedFilesUnavailable)
  await assert.rejects(keepPlaced(null, 'file.place', { path: 'images/a.png' }, 'no store'), /no store/)
  await keepPlaced(store(false), 'object.opacity', { opacity: 1 }, 'no store')
})

test('what the engine placed itself goes to the host once', async () => {
  const host = store()
  const kept = new Set()
  assert.equal(await keepHeld(host, engine([[REF, 'image/tiff']]), kept), 1)
  assert.equal(await keepHeld(host, engine([[REF, 'image/tiff']]), kept), 0)
  assert.equal(host.kept.get(REF).mime, 'image/tiff')
})

test('the engine is handed what it lacks and the host has', async () => {
  const host = store()
  await host.put(new Uint8Array([9, 9]), 'image/png')
  const lacking = engine([], [REF, 'kition-asset:' + 'b'.repeat(64)])
  assert.equal(await feedEngine(host, lacking, new Set()), true)
  assert.deepEqual(lacking.given, [[REF, 2]])
  assert.equal(await feedEngine(store(false), engine([], [REF]), new Set()), false)
  assert.equal(mimeOf('scan.tif'), 'image/tiff')
  assert.equal(mimeOf('poster.psd'), 'image/vnd.adobe.photoshop')
  assert.equal(mimeOf('art.eps'), 'application/postscript')
})
