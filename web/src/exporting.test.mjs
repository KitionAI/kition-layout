// Export's file handling: node --test src/exporting.test.mjs (Node strips the module's types).
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { EXTENSION, FORMATS, bytesOf, exportRequest, exportStem, exportedFiles, requireWrittenPath } from './exporting.ts'

const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))

test('kit.json declares every format the dialog writes, so the host accepts the new file', () => {
  const declared = new Map(manifest.exports.map((entry) => [entry.extension, entry]))
  for (const format of FORMATS) assert.ok(declared.has(EXTENSION[format]), `${format} is declared`)
  assert.equal(declared.get('idml').mime, 'application/vnd.adobe.indesign-idml-package')
  assert.equal(declared.get('epub').mime, 'application/epub+zip')
  assert.deepEqual(manifest.agent.export, { command: 'file.export', data: 'data', params: {} })
})

test('IDML, EPUB, PDF and HTML ask the engine for the bytes, never a path', () => {
  assert.deepEqual(exportRequest({ format: 'idml', bleed: true }), { command: 'file.export', params: { format: 'idml' } })
  assert.deepEqual(exportRequest({ format: 'epub', pages: '1', bleed: true }), { command: 'file.export', params: { format: 'epub' } })
  assert.deepEqual(exportRequest({ format: 'pdf', pages: '2-3', bleed: true }), { command: 'file.export', params: { format: 'pdf', pages: '2-3', bleed: true } })
  assert.deepEqual(exportRequest({ format: 'html', bleed: false }), { command: 'file.export', params: { format: 'html' } })
  assert.deepEqual(exportRequest({ format: 'pdf', path: 'work/Poster.pdf' }), { command: 'file.export', params: { format: 'pdf' } })
  // JPEG has no transparency: the paper.
  assert.deepEqual(exportRequest({ format: 'jpg', background: 'transparent', quality: 80 }), { command: 'file.export', params: { format: 'jpg', quality: 80 } })
  assert.deepEqual(exportRequest({ format: 'png', background: 'transparent', quality: 80 }), { command: 'file.export', params: { format: 'png', background: 'transparent' } })
})

test('names the file after the document', async () => {
  assert.equal(exportStem('Poster.klayout'), 'Poster')
  assert.equal(exportStem('.klayout'), 'Untitled')
  const one = await exportedFiles({ data: 'UEsDBA==' }, 'Poster', 'idml', 1)
  assert.deepEqual(one.map((file) => file.name), ['Poster.idml'])
  assert.equal(new TextDecoder().decode(one[0].bytes), 'PK\x03\x04')
})

test('names pictures of several pages by page, and an alternate layout\'s by its name', async () => {
  const picture = (page, layout) => ({ page, layout, id: `out-${page}` })
  const take = async (id) => Uint8Array.of(Number(id.slice(4)))
  assert.deepEqual((await exportedFiles({ outputs: [picture(1, null), picture(2, null)] }, 'Poster', 'png', 1, take)).map((file) => file.name), ['Poster-1.png', 'Poster-2.png'])
  assert.deepEqual((await exportedFiles({ data: 'iVBORw==', files: [picture(3, null)] }, 'Poster', 'jpg', 1)).map((file) => file.name), ['Poster.jpg'])
  // Every size: the first page of the original and of each alternate layout.
  const sizes = { outputs: [picture(1, null), picture(2, 'Square'), picture(3, 'Story / Tall')] }
  const files = await exportedFiles(sizes, 'Poster', 'png', 3, take)
  assert.deepEqual(files.map((file) => [...file.bytes]), [[1], [2], [3]])
  assert.deepEqual(files.map((file) => file.name), ['Poster.png', 'Poster-Square.png', 'Poster-Story - Tall.png'])
  await assert.rejects(exportedFiles({ bytes: 4 }, 'Poster', 'pdf', 1), /answered no file/)
})

test('a host write succeeds only with the path the host actually committed', () => {
  for (const path of ['work/Poster 2.idml', 'work/Poster 2.epub']) assert.equal(requireWrittenPath(path, ''), path)
  for (const path of [undefined, null, '']) assert.throws(() => requireWrittenPath(path, 'the host did not write Poster.idml'), /did not write Poster.idml/)
})

test('reads the file from data, base64 or text', () => {
  assert.equal(new TextDecoder().decode(bytesOf({ data: 'UEsDBA==' })), 'PK\x03\x04')
  assert.equal(new TextDecoder().decode(bytesOf({ base64: 'JVBERi0=' })), '%PDF-')
  assert.equal(new TextDecoder().decode(bytesOf({ text: '<!doctype html>' })), '<!doctype html>')
  assert.equal(bytesOf({ bytes: 4 }), null)
  assert.equal(bytesOf(null), null)
})
