// Placed files in the host's asset store, without a browser: node --test src/assets.test.mjs
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { PlacedFilesUnavailable, feedBefore, feedEngine, keepHeld, keepPlaced, leftOut, mimeOf } from './assets.ts'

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

test('an output waits for the pictures the layout uses, and not for one that never comes', async () => {
  const host = store()
  await host.put(new Uint8Array([9, 9]), 'image/png')
  const missing = 'kition-asset:' + 'b'.repeat(64)
  const get = host.get
  let slow = 0
  host.get = async (ref) => {
    if (ref === missing) return new Promise(() => {})
    slow += 1
    await new Promise((resolve) => setTimeout(resolve, 20))
    return get(ref)
  }
  // The picture that is on its way is in the engine when the output starts, whatever comes first.
  for (const wanted of [[REF, missing], [missing, REF]]) {
    const lacking = engine([], wanted)
    assert.equal(await feedBefore(host, lacking, new Set(), 200), true)
    assert.deepEqual(lacking.given, [[REF, 2]])
  }
  assert.equal(slow, 2)
  // A viewer's host may give pictures without keeping new ones.
  const reader = { ...host, keeps: () => false }
  const lacking = engine([], [REF])
  assert.equal(await feedBefore(reader, lacking, new Set(), 200), true)
  // Nothing lacking: no wait. An engine that fails to say: the output goes on.
  assert.equal(await feedBefore(host, engine([], []), new Set(), 200), false)
  assert.equal(await feedBefore(host, { ...engine(), wanted: async () => { throw new Error('busy') } }, new Set(), 200), false)
})

test('what an output left out is read from its answer', () => {
  const answer = JSON.stringify({ format: 'pdf', data: '', warnings: ['image `a.png` is missing and was skipped', 'fonts'] })
  assert.deepEqual(leftOut('file.export', answer), ['image `a.png` is missing and was skipped', 'fonts'])
  assert.deepEqual(leftOut('file.print', answer).length, 2)
  assert.deepEqual(leftOut('file.export', JSON.stringify({ format: 'png', warnings: [] })), [])
  assert.deepEqual(leftOut('file.export', null), [])
  assert.deepEqual(leftOut('preflight.run', answer), [], 'not an output')
})
