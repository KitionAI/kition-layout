// Save as Kition Layout, without a browser: node --test src/saveAs.test.mjs
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { layoutPathFor, otherFormat } from './saveAs.ts'

test('only a file of another format offers Save as Kition Layout', () => {
  assert.equal(otherFormat('Brochures/Spring.idml'), true)
  assert.equal(otherFormat('Brochures/Spring.klayout'), false)
  assert.equal(otherFormat('Spring.KLAYOUT'), false)
  assert.equal(otherFormat(''), false)
})

test('the layout is written beside the file, named after it', () => {
  assert.equal(layoutPathFor('Brochures/Spring.idml', 'Spring.idml'), 'Brochures/Spring.klayout')
  assert.equal(layoutPathFor('Spring.idml', ''), 'Spring.klayout')
  assert.equal(layoutPathFor('a/b/c.d.idml', 'c.d.idml'), 'a/b/c.d.klayout')
})
